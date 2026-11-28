//! Remembers a completed automatic preload beside the work it leaves on disk.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub(crate) struct Saved {
    shaders: PathBuf,
    file: PathBuf,
}

impl Saved {
    pub(crate) fn for_launch(program: &Path, title: &Path) -> Option<Self> {
        let renderer = victory_hle::known_pipelines::preload_fingerprint()?;
        let mut key = blake3::Hasher::new();
        key.update(renderer.as_bytes());
        key.update(&crate::windows_build().unwrap_or(0).to_le_bytes());
        for path in [program, title] {
            // The driver keeps warm pipelines by program path. File metadata
            // detects replacements without rereading the installed title.
            let metadata = path.metadata().ok()?;
            let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            key.update(path.as_os_str().as_encoded_bytes());
            key.update(&[0]);
            key.update(&metadata.len().to_le_bytes());
            key.update(&modified.as_nanos().to_le_bytes());
        }
        let shaders = victory_core::Config::load().ok()?.cache_subdir("shaders").ok()?;
        let file = shaders.join(format!("preload-v1-{}", key.finalize().to_hex()));
        Some(Self { shaders, file })
    }

    fn artifacts(&self) -> io::Result<[u8; 2]> {
        let pipelines = self.shaders.with_file_name("pipelines");
        // The warm step always opens this book, even when nothing is known yet.
        pipelines.join("warm-done.txt").metadata()?;
        // The shader cache names its top-level shard directories by two hex digits.
        let mut has_shaders = false;
        for entry in fs::read_dir(&self.shaders)? {
            let entry = entry?;
            let name = entry.file_name();
            let bytes = name.as_encoded_bytes();
            if bytes.len() == 2 && bytes.iter().all(u8::is_ascii_hexdigit) && entry.file_type()?.is_dir() {
                has_shaders = true;
                break;
            }
        }
        // The library may be empty on a first run, or waiting to replace its
        // previous file at the next start.
        let has_library = ["host-pipelines.bin", "host-pipelines.next"].into_iter().any(|name| {
            pipelines.join(name).metadata().is_ok_and(|file| file.is_file() && file.len() > 0)
        });
        Ok([u8::from(has_shaders), u8::from(has_library)])
    }

    pub(crate) fn complete(&self) -> bool {
        let Ok(required) = fs::read(&self.file) else { return false };
        let Ok(available) = self.artifacts() else { return false };
        required.len() == available.len() && required.into_iter().zip(available).all(|(need, have)| need <= have)
    }

    pub(crate) fn save(&self) -> io::Result<()> {
        let artifacts = self.artifacts()?;
        // A write interrupted before the rename cannot look like completion.
        let staged = self.file.with_extension(format!("tmp-{}", std::process::id()));
        fs::write(&staged, artifacts)?;
        let saved = fs::rename(&staged, &self.file);
        if saved.is_err() {
            let _ = fs::remove_file(staged);
        }
        saved
    }
}
