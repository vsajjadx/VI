use std::io::{self, Read, Write};

use darner_shader::emit::{self as donor, HostShader};

const MAX_BYTES: u64 = 512 * 1024;

fn main() {
    if let Err(error) = compile() {
        eprintln!("water compiler: {error}");
        std::process::exit(1);
    }
}

fn compile() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<u32> = std::env::args()
        .skip(1)
        .map(|value| value.parse())
        .collect::<Result<_, _>>()?;
    let [wave, limit, raw_views, rdna] = args.as_slice() else {
        return Err("expected wave size, heap limit, raw descriptor offset and architecture".into());
    };
    if *wave != 32 || *rdna != 0 || *limit == 0 || *raw_views != 0 {
        return Err("unsupported host settings for the folded translation".into());
    }
    donor::set_host_max_wave(*wave);
    donor::set_view_heap_limit(*limit);
    let mut input = io::stdin().lock();
    let mut magic = [0; 4];
    input.read_exact(&mut magic)?;
    if &magic != b"VWI2" {
        return Err("incompatible water compiler input".into());
    }
    let mut stock_hash = [0; blake3::OUT_LEN];
    let mut bindings = [0; blake3::OUT_LEN];
    input.read_exact(&mut stock_hash)?;
    input.read_exact(&mut bindings)?;
    let mut guest = Vec::new();
    input.take(MAX_BYTES + 1).read_to_end(&mut guest)?;
    if guest.len() as u64 > MAX_BYTES {
        return Err("input exceeds the shader limit".into());
    }
    let mut folded = donor::translate_folded_compute(&guest)?;
    if folded.stage != darner_shader::HwStage::Cs
        || folded.ray_queries != Default::default()
        || binding_identity(&folded).as_bytes() != &bindings
    {
        return Err("the folded shader requires different host bindings".into());
    }

    // the emitter supplies a signed-container hash itself. when an SDK
    // validator is installed, also check the emitted module and sign in place.
    #[cfg(windows)]
    if let Some(path) = donor::validator::Validator::default_path() {
        donor::validator::Validator::load(Some(&path))?.validate(&mut folded.dxil)?;
    }
    if folded.dxil.len() as u64 > MAX_BYTES {
        return Err("folded payload exceeds the shader limit".into());
    }
    let mut output = io::stdout().lock();
    output.write_all(b"VWF1")?;
    output.write_all(&stock_hash)?;
    output.write_all(blake3::hash(&folded.dxil).as_bytes())?;
    output.write_all(&folded.dxil)?;
    output.flush()?;
    Ok(())
}

fn binding_identity(shader: &HostShader) -> blake3::Hash {
    blake3::hash(format!("{:?}", (
        shader.stage, &shader.user_data, &shader.samplers, &shader.static_samplers,
        &shader.root_cbvs, &shader.root_srvs, &shader.root_uavs, &shader.root_indexed_views,
    )).as_bytes())
}
