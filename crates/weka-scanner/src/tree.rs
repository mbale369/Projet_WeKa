//! Bounded source walking. Metadata for display; content hashing for explicit jobs.
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use weka_core::{Error, Project, Result, SourceEntry, SourceStamp};
pub fn inspect(project: &Project, hash: bool) -> Result<SourceStamp> {
    weka_core::validate_exclusions(&project.exclusions)?;
    let root = weka_security::no_symlinks(&project.path)?;
    let dev_number = device(&root)?;
    let mut pending = vec![root.clone()];
    let mut entries = Vec::new();
    let mut bytes = 0u64;
    let mut path_bytes = 0usize;
    while let Some(dir) = pending.pop() {
        for child in fs::read_dir(dir)? {
            let path = child?.path();
            let relative = path
                .strip_prefix(&root)
                .map_err(|_| Error::new("unsafe_path", "Path outside source"))?;
            if project.exclusions.iter().any(|p| relative.starts_with(p)) {
                continue;
            }
            path_bytes += relative.as_os_str().len();
            if path_bytes > 8 * 1024 * 1024 {
                return Err(Error::new(
                    "scan_limit",
                    "Source path metadata exceeds 8 MiB",
                ));
            }
            let metadata = path.symlink_metadata()?;
            if weka_security::is_link_or_reparse(&metadata) {
                return Err(Error::new(
                    "symlink",
                    format!(
                        "Symlink refused unless explicitly excluded: {}",
                        relative.display()
                    ),
                ));
            }
            if device(&path)? != dev_number {
                return Err(Error::new("mount_changed", "Nested mount refused"));
            }
            if !metadata.is_file() && !metadata.is_dir() {
                return Err(Error::new("unsupported_file", "Special file refused"));
            }
            if metadata.is_file() {
                bytes = bytes
                    .checked_add(metadata.len())
                    .ok_or_else(|| Error::new("scan_limit", "Byte count overflow"))?;
            }
            if bytes > 2 * 1024 * 1024 * 1024 || entries.len() >= 100_000 {
                return Err(Error::new(
                    "scan_limit",
                    "Source exceeds 2 GiB or 100000 entries",
                ));
            }
            let modified_ns = metadata
                .modified()?
                .duration_since(UNIX_EPOCH)
                .map_err(|_| Error::new("clock", "Unsupported timestamp"))?
                .as_nanos();
            #[cfg(unix)]
            let permissions = {
                use std::os::unix::fs::PermissionsExt;
                metadata.permissions().mode() & 0o777
            };
            #[cfg(not(unix))]
            let permissions = 0;
            let directory = metadata.is_dir();
            let digest = if hash && !directory {
                let mut file = fs::File::open(&path)?;
                let mut hasher = blake3::Hasher::new();
                let mut buffer = [0u8; 128 * 1024];
                let mut read = 0u64;
                loop {
                    let n = file.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    read += n as u64;
                    if read > metadata.len() {
                        return Err(Error::new("source_changed", "File changed during hashing"));
                    }
                    hasher.update(&buffer[..n]);
                }
                if read != metadata.len() {
                    return Err(Error::new("source_changed", "File changed during hashing"));
                }
                Some(hasher.finalize().to_hex().to_string())
            } else {
                None
            };
            entries.push(SourceEntry {
                path: relative.to_owned(),
                size: if directory { 0 } else { metadata.len() },
                modified_ns,
                permissions,
                directory,
                hash: digest,
            });
            if directory {
                pending.push(path);
            }
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    let meta = entries
        .iter()
        .map(|e| (&e.path, e.size, e.modified_ns, e.permissions, e.directory))
        .collect::<Vec<_>>();
    let metadata_digest = blake3::hash(&serde_json::to_vec(&meta)?)
        .to_hex()
        .to_string();
    let content_digest = if hash {
        Some(
            blake3::hash(&serde_json::to_vec(
                &entries
                    .iter()
                    .map(|e| (&e.path, e.size, e.directory, &e.hash))
                    .collect::<Vec<_>>(),
            )?)
            .to_hex()
            .to_string(),
        )
    } else {
        None
    };
    Ok(SourceStamp {
        entries,
        bytes,
        metadata_digest,
        content_digest,
    })
}
/// Links that `inspect` would refuse, so a person can leave them out at once.
pub fn links(project: &Project) -> Result<Vec<PathBuf>> {
    let root = weka_security::no_symlinks(&project.path)?;
    let mut pending = vec![root.clone()];
    let mut found = Vec::new();
    let mut seen = 0usize;
    while let Some(dir) = pending.pop() {
        for child in fs::read_dir(dir)? {
            let path = child?.path();
            let relative = path
                .strip_prefix(&root)
                .map_err(|_| Error::new("unsafe_path", "Path outside source"))?;
            if project.exclusions.iter().any(|p| relative.starts_with(p)) {
                continue;
            }
            seen += 1;
            if seen > 100_000 {
                return Err(Error::new("scan_limit", "Source exceeds 100000 entries"));
            }
            let metadata = path.symlink_metadata()?;
            if weka_security::is_link_or_reparse(&metadata) {
                found.push(relative.to_owned());
            } else if metadata.is_dir() {
                pending.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}
fn device(path: &Path) -> Result<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(path.symlink_metadata()?.dev())
    }
    #[cfg(not(unix))]
    {
        Ok(weka_security::file_identity(path)?.device)
    }
}
