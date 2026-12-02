//! two optional wave32 translations kept apart from the stock shader cache.

use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::OnceLock,
};

use vi_pipeline::{Cache, CacheKey, Converter};
use vi_shader::{Container, FourCC, HwStage, emit::HostShader};

const MAX_BYTES: usize = 512 * 1024;
const HEADER: usize = 4 + 2 * blake3::OUT_LEN;

struct Compiler {
    path: PathBuf,
    identity: blake3::Hash,
    cache: Cache,
}

/// `VI_WATER_FOLD=1` selects the local compiler for the two water passes.
/// unset leaves the old shader and cache as they were.
pub(super) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VI_WATER_FOLD").is_some_and(|v| v == "1"))
}

fn compiler() -> Option<&'static Compiler> {
    static COMPILER: OnceLock<Option<Compiler>> = OnceLock::new();
    COMPILER.get_or_init(|| {
        let open = || -> anyhow::Result<_> {
            let path = match std::env::var_os("VI_WATER_COMPILER") {
                Some(path) => PathBuf::from(path),
                None => std::env::current_exe()?.with_file_name("VI-Water-Compiler.exe"),
            };
            let identity = blake3::hash(&std::fs::read(&path)?);
            let dir = std::env::var_os("VI_WATER_FOLD_DIR").map(PathBuf::from)
                .or_else(|| std::env::var_os("VI_CACHE_DIR").map(|dir| PathBuf::from(dir).join("water-fold")))
                .ok_or_else(|| anyhow::anyhow!("set a local water cache directory"))?;
            Ok(Compiler { path, identity, cache: Cache::open(dir)? })
        };
        match open() {
            Ok(compiler) => Some(compiler),
            Err(error) => {
                tracing::warn!(%error, "water compiler unavailable; using original shaders");
                None
            }
        }
    }).as_ref()
}

pub(super) fn apply(container: &[u8], stock: &mut HostShader) -> bool {
    if !enabled() || stock.stage != HwStage::Cs || container.len() > MAX_BYTES {
        return false;
    }
    let settings = vi_shader::emit::host_settings();
    if settings[0] != 32 || settings[1] == 0 || settings[2] != 0 || settings[3] != 0 {
        return false;
    }
    let Some(compiler) = compiler() else { return false };
    let stock_hash = blake3::hash(&stock.dxil);
    let bindings = binding_identity(stock);
    let converter = Fold { compiler, settings, stock_hash, bindings, container };
    let mut key = Vec::with_capacity(4 * blake3::OUT_LEN + 16);
    key.extend_from_slice(blake3::hash(container).as_bytes());
    key.extend_from_slice(stock_hash.as_bytes());
    key.extend_from_slice(bindings.as_bytes());
    key.extend_from_slice(compiler.identity.as_bytes());
    for setting in settings {
        key.extend_from_slice(&setting.to_le_bytes());
    }

    // the worker reads the replacement into the allocation passed to the
    // driver. no per-frame copies, guest memory moves or uploads are added.
    match load(&converter, &key) {
        Ok(dxil) => {
            stock.dxil = dxil;
            tracing::info!("folded water shader selected");
            true
        }
        Err(error) => {
            tracing::warn!(%error, "using the original water shader");
            false
        }
    }
}

fn load(converter: &Fold<'_>, key: &[u8]) -> anyhow::Result<Vec<u8>> {
    let cache = &converter.compiler.cache;
    let path = match cache.get_or_convert(converter, key) {
        Ok(path) => path,
        Err(error) => {
            // another runtime may have published the same conversion first.
            let published = cache.path_for(&CacheKey::new(converter, key));
            if !published.is_file() {
                return Err(error);
            }
            published
        }
    };
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    anyhow::ensure!((HEADER as u64..=(HEADER + MAX_BYTES) as u64).contains(&len), "invalid folded shader size");
    let mut header = [0; HEADER];
    file.read_exact(&mut header)?;
    let mut dxil = vec![0; len as usize - HEADER];
    file.read_exact(&mut dxil)?;
    check(&header, &dxil, &converter.stock_hash)?;
    Ok(dxil)
}

struct Fold<'a> {
    compiler: &'a Compiler,
    settings: [u32; 4],
    stock_hash: blake3::Hash,
    bindings: blake3::Hash,
    container: &'a [u8],
}

impl Converter for Fold<'_> {
    fn id(&self) -> &'static str { "water-fold.dxil" }
    fn version(&self) -> u32 { 2 }

    fn convert(&self, _: &[u8]) -> anyhow::Result<Vec<u8>> {
        let mut command = Command::new(&self.compiler.path);
        command.args(self.settings.map(|value| value.to_string()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("DARNER_") {
                command.env_remove(name);
            }
        }
        let mut child = command.spawn()?;
        let mut input = child.stdin.take().expect("piped input");
        let output = child.stdout.take().expect("piped output");
        let result = std::thread::scope(|scope| {
            let (done, reply) = std::sync::mpsc::sync_channel(1);
            scope.spawn(move || {
                let read = || -> std::io::Result<Vec<u8>> {
                    input.write_all(b"VWI2")?;
                    input.write_all(self.stock_hash.as_bytes())?;
                    input.write_all(self.bindings.as_bytes())?;
                    input.write_all(self.container)?;
                    drop(input);
                    let mut bytes = Vec::new();
                    output.take((HEADER + MAX_BYTES + 1) as u64).read_to_end(&mut bytes)?;
                    Ok(bytes)
                };
                let _ = done.send(read());
            });
            match reply.recv_timeout(std::time::Duration::from_secs(8)) {
                Ok(output) => output.map_err(anyhow::Error::from),
                Err(_) => {
                    let _ = child.kill();
                    Err(anyhow::anyhow!("water compiler did not finish in time"))
                }
            }
        }).and_then(|output| {
            anyhow::ensure!((HEADER..=HEADER + MAX_BYTES).contains(&output.len()), "invalid compiler output size");
            anyhow::ensure!(child.wait()?.success(), "water compiler failed");
            let (header, dxil) = output.split_at(HEADER);
            check(header, dxil, &self.stock_hash)?;
            Ok(output)
        });
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    }
}

fn check(header: &[u8], dxil: &[u8], stock: &blake3::Hash) -> anyhow::Result<()> {
    anyhow::ensure!(header.starts_with(b"VWF1") && &header[4..4 + blake3::OUT_LEN] == stock.as_bytes(),
        "the folded shader does not match the stock translation");
    anyhow::ensure!(&header[4 + blake3::OUT_LEN..HEADER] == blake3::hash(dxil).as_bytes(), "damaged folded shader");
    let shader = Container::parse(dxil)?;
    let psv = shader.part(FourCC::PSV0).ok_or_else(|| anyhow::anyhow!("missing pipeline metadata"))?;
    let word = |at| psv.data.get(at..at + 4)
        .and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes);
    anyhow::ensure!(shader.part(FourCC::DXIL).is_some()
        && word(0).is_some_and(|n| n >= 48)
        && psv.data.get(28) == Some(&5)
        && [word(20), word(24)] == [Some(32); 2]
        && [word(40), word(44), word(48)] == [Some(32), Some(1), Some(1)],
        "the compiler did not return a folded compute wave");
    Ok(())
}

fn binding_identity(shader: &HostShader) -> blake3::Hash {
    blake3::hash(format!("{:?}", (
        shader.stage, &shader.user_data, &shader.samplers, &shader.static_samplers,
        &shader.root_cbvs, &shader.root_srvs, &shader.root_uavs, &shader.root_indexed_views,
    )).as_bytes())
}
