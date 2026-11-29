//! Remembers a completed automatic preload beside the work it leaves on disk.

use std::fs;
use std::io::{self, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Held by the process writing preload progress and its completion receipt.
/// Windows releases the exclusive open even when that process is killed.
pub(crate) fn lock() -> anyhow::Result<fs::File> {
    let config = vi_core::Config::load()?;
    vi_core::ensure_outside_repo(&config.cache_dir)?;
    fs::create_dir_all(&config.cache_dir)?;
    let path = config.cache_dir.join("preload.lock");
    loop {
        match fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(&path) {
            Ok(file) => return Ok(file),
            Err(error) if matches!(error.raw_os_error(), Some(32 | 33)) => {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

pub(crate) struct Saved {
    shaders: PathBuf,
    file: PathBuf,
    renderer: blake3::Hash,
    windows_build: u32,
    sources: blake3::Hash,
}

type Stamp = (u64, u128);

fn file_stamp(path: &Path) -> io::Result<Stamp> {
    let metadata = path.metadata()?;
    let modified = metadata.modified()?.duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
    Ok((metadata.len(), modified.as_nanos()))
}

fn key(
    renderer: blake3::Hash,
    windows_build: u32,
    program: &Path,
    title: &Path,
    title_stamp: Stamp,
    legacy_program_stamp: Option<Stamp>,
) -> blake3::Hash {
    let mut key = blake3::Hasher::new();
    key.update(renderer.as_bytes());
    key.update(&windows_build.to_le_bytes());
    for (path, stamp) in [(program, legacy_program_stamp), (title, Some(title_stamp))] {
        key.update(path.as_os_str().as_encoded_bytes());
        key.update(&[0]);
        if let Some((length, modified)) = stamp {
            key.update(&length.to_le_bytes());
            key.update(&modified.to_le_bytes());
        }
    }
    key.finalize()
}

fn has_shader(shaders: &Path) -> io::Result<bool> {
    // vi-pipeline publishes 64 hex digits split into a two-digit shard and
    // a 62-digit file. staging files and empty shards are not translations.
    for shard in fs::read_dir(shaders)? {
        let shard = shard?;
        let name = shard.file_name();
        let bytes = name.as_encoded_bytes();
        if bytes.len() != 2 || !bytes.iter().all(u8::is_ascii_hexdigit) || !shard.file_type()?.is_dir() {
            continue;
        }
        for entry in fs::read_dir(shard.path())? {
            let entry = entry?;
            let name = entry.file_name();
            let bytes = name.as_encoded_bytes();
            if bytes.len() == 62 && bytes.iter().all(u8::is_ascii_hexdigit)
                && entry.metadata().is_ok_and(|file| file.is_file() && file.len() > 0)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

impl Saved {
    pub(crate) fn for_launch(program: &Path, title: &Path) -> anyhow::Result<Self> {
        let renderer = vi_hle::known_pipelines::preload_fingerprint()
            .ok_or_else(|| anyhow::anyhow!("could not identify a compatible renderer for shader preload"))?;
        let windows_build = crate::windows_build().unwrap_or(0);
        let cfg = vi_core::Config::load()?;
        let shaders = cfg.cache_dir.join("shaders");
        vi_core::ensure_outside_repo(&shaders)?;
        let sources = crate::translate::source_fingerprint(title, &cfg.cache_dir)?;
        Ok(Self::in_cache(shaders, renderer, windows_build, program, title, sources)?)
    }

    fn in_cache(
        shaders: PathBuf,
        renderer: blake3::Hash,
        windows_build: u32,
        program: &Path,
        title: &Path,
        sources: blake3::Hash,
    ) -> io::Result<Self> {
        // v3 excludes the old receipts that could claim incomplete work.
        // The program path still matters to the driver's pipeline cache.
        let key = key(renderer, windows_build, program, title, file_stamp(title)?, None);
        let mut hash = blake3::Hasher::new();
        hash.update(key.as_bytes());
        hash.update(sources.as_bytes());
        let file = shaders.join(format!("preload-v3-{}", hash.finalize().to_hex()));
        Ok(Self { shaders, file, renderer, windows_build, sources })
    }

    /// Recognizes the old receipt without promoting its unverified outcome.
    pub(crate) fn has_legacy(&self, program: &Path, previous_program: &Path, title: &Path) -> io::Result<bool> {
        let title_stamp = file_stamp(title)?;
        let current = key(self.renderer, self.windows_build, program, title, title_stamp, None);
        if self.shaders.join(format!("preload-v2-{}", current.to_hex())).is_file() {
            return Ok(true);
        }
        // v1 included the original installed path and the original binary's
        // metadata. the backup supplies only the metadata, not its new name.
        let legacy = key(self.renderer, self.windows_build, program, title, title_stamp, Some(file_stamp(previous_program)?));
        let file = self.shaders.join(format!("preload-v1-{}", legacy.to_hex()));
        Ok(file.is_file())
    }

    pub(crate) fn verify_sources(&self, title: &Path) -> anyhow::Result<()> {
        let cache = self.shaders.parent().ok_or_else(|| anyhow::anyhow!("invalid shader cache path"))?;
        anyhow::ensure!(
            crate::translate::source_fingerprint(title, cache)? == self.sources,
            "the title's shader inputs changed during preload"
        );
        Ok(())
    }

    fn artifacts(&self, inspect: [u8; 2]) -> io::Result<[u8; 2]> {
        let pipelines = self.shaders.with_file_name("pipelines");
        // The warm step always opens this book, even when nothing is known yet.
        if !pipelines.join(crate::warm::DONE_FILE).symlink_metadata()?.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the warm pipeline book is not a file"));
        }
        let has_shaders = inspect[0] != 0 && has_shader(&self.shaders)?;
        // The library may be empty on a first run, or waiting to replace its
        // previous file at the next start.
        let has_library = inspect[1] != 0 && ["host-pipelines.bin", "host-pipelines.next"].into_iter().any(|name| {
            pipelines.join(name).metadata().is_ok_and(|file| file.is_file() && file.len() > 0)
        });
        Ok([u8::from(has_shaders), u8::from(has_library)])
    }

    pub(crate) fn complete(&self) -> bool {
        self.complete_at(&self.file)
    }

    fn complete_at(&self, file: &Path) -> bool {
        let Ok(required) = fs::read(file) else { return false };
        let Ok(required) = <[u8; 2]>::try_from(required) else { return false };
        let Ok(available) = self.artifacts(required) else { return false };
        required.into_iter().zip(available).all(|(need, have)| need <= have)
    }

    pub(crate) fn save(&self) -> io::Result<()> {
        let artifacts = self.artifacts([1, 1])?;
        // A write interrupted before the rename cannot look like completion.
        let staged = self.file.with_extension(format!("tmp-{}", std::process::id()));
        let saved = (|| {
            let mut file = fs::File::create(&staged)?;
            file.write_all(&artifacts)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&staged, &self.file)
        })();
        if saved.is_err() {
            let _ = fs::remove_file(staged);
        }
        saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let dir = std::env::temp_dir().join(format!("vi-preload-cache-{}-{nonce}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            fs::create_dir(dir.join("shaders")).unwrap();
            fs::create_dir(dir.join("pipelines")).unwrap();
            fs::write(dir.join("pipelines").join(crate::warm::DONE_FILE), b"").unwrap();
            Self(dir)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn completion_survives_replacing_only_the_runtime() {
        let fixture = Fixture::new();
        let shaders = fixture.0.join("shaders");
        let program = fixture.0.join("runtime.exe");
        let title = fixture.0.join("title.exe");
        let renderer = blake3::hash(b"translation and driver");
        let sources = blake3::hash(b"assets");
        fs::write(&program, b"original runtime").unwrap();
        fs::write(&title, b"title").unwrap();
        let saved = || Saved::in_cache(shaders.clone(), renderer, 26200, &program, &title, sources).unwrap();
        saved().save().unwrap();

        fs::write(&program, b"updated runtime with the new HUD").unwrap();
        assert!(saved().complete());
        assert!(!Saved::in_cache(shaders.clone(), blake3::hash(b"new translator"), 26200, &program, &title, sources).unwrap().complete());
        assert!(!Saved::in_cache(shaders.clone(), renderer, 26201, &program, &title, sources).unwrap().complete());
        assert!(!Saved::in_cache(shaders.clone(), renderer, 26200, &program, &title, blake3::hash(b"new assets")).unwrap().complete());
        fs::write(&title, b"updated title").unwrap();
        assert!(!saved().complete());
    }

    #[test]
    fn legacy_receipts_do_not_mark_the_new_preload_complete() {
        let fixture = Fixture::new();
        let shaders = fixture.0.join("shaders");
        let program = fixture.0.join("runtime.exe");
        let previous = fixture.0.join("backup.exe");
        let title = fixture.0.join("title.exe");
        let renderer = blake3::hash(b"translation and driver");
        let sources = blake3::hash(b"assets");
        fs::write(&program, b"updated runtime").unwrap();
        fs::write(&previous, b"original runtime").unwrap();
        fs::write(&title, b"title").unwrap();
        let saved = Saved::in_cache(shaders.clone(), renderer, 26200, &program, &title, sources).unwrap();
        let mut legacy = blake3::Hasher::new();
        legacy.update(renderer.as_bytes());
        legacy.update(&26200u32.to_le_bytes());
        for (path, file) in [(&program, &previous), (&title, &title)] {
            let (length, modified) = file_stamp(file).unwrap();
            legacy.update(path.as_os_str().as_encoded_bytes());
            legacy.update(&[0]);
            legacy.update(&length.to_le_bytes());
            legacy.update(&modified.to_le_bytes());
        }
        fs::write(shaders.join(format!("preload-v1-{}", legacy.finalize().to_hex())), [1, 0]).unwrap();

        assert!(saved.has_legacy(&program, &previous, &title).unwrap());
        assert!(!saved.complete());
        let shard = shaders.join("ab");
        fs::create_dir(&shard).unwrap();
        fs::write(shard.join(".tmp-0-1"), b"staging shader").unwrap();
        let shader = shard.join("0".repeat(62));
        fs::write(&shader, b"").unwrap();
        assert!(saved.has_legacy(&program, &previous, &title).unwrap());
        assert!(!saved.complete());
        fs::write(&shader, b"published shader").unwrap();
        assert!(!saved.has_legacy(&program, &program, &title).unwrap());
        assert!(!saved.complete());
        saved.save().unwrap();
        assert!(saved.complete());
        fs::remove_file(shader).unwrap();
        assert!(!saved.complete());
    }
}
