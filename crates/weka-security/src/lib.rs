//! Conservative path validation. No following symlinks in approved roots.
mod platform;
pub mod secrets;
pub use platform::{
    FileIdentity, default_data_dir, file_identity, is_link_or_reparse, windows_drive_root,
};
use std::path::{Component, Path, PathBuf};
use weka_core::{Error, Result};

pub fn relative(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(Error::new(
            "unsafe_path",
            "Expected non-empty relative normal components",
        ));
    }
    Ok(())
}
pub fn no_symlinks(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(Error::new("unsafe_path", "Expected absolute path"));
    }
    #[cfg(windows)]
    platform::validate_windows_local_path(path)?;
    let mut current = PathBuf::new();
    for c in path.components() {
        if matches!(c, Component::ParentDir | Component::CurDir) {
            return Err(Error::new("unsafe_path", "Non-normal path"));
        }
        current.push(c);
        #[cfg(windows)]
        if matches!(c, Component::Prefix(_)) {
            continue;
        }
        let metadata = current.symlink_metadata()?;
        if platform::is_link_or_reparse(&metadata) {
            return Err(Error::new("symlink", "Symlink traversal refused"));
        }
    }
    let canonical = current.canonicalize()?;
    #[cfg(windows)]
    platform::validate_windows_local_path(&canonical)?;
    Ok(canonical)
}
pub fn child(root: &Path, path: &Path) -> Result<PathBuf> {
    relative(path)?;
    let root = no_symlinks(root)?;
    let joined = root.join(path);
    let mut current = root;
    for c in path.components() {
        current.push(c);
        match current.symlink_metadata() {
            Ok(m) if platform::is_link_or_reparse(&m) => {
                return Err(Error::new("symlink", "Symlink refused"));
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(joined)
}

pub fn create_private_directories(path: &Path) -> Result<PathBuf> {
    if cfg!(windows) {
        return Err(Error::new(
            "native_private_acl_unqualified",
            "Private directory ACL handling must be qualified before Windows catalogue creation",
        ));
    }
    if !path.is_absolute() {
        return Err(Error::new("unsafe_path", "Expected absolute directory"));
    }
    let mut current = PathBuf::new();
    for part in path.components() {
        if matches!(part, Component::ParentDir | Component::CurDir) {
            return Err(Error::new("unsafe_path", "Non-normal directory path"));
        }
        current.push(part);
        match current.symlink_metadata() {
            Ok(m) if platform::is_link_or_reparse(&m) || !m.is_dir() => {
                return Err(Error::new(
                    "unsafe_path",
                    "Directory traverses symlink or non-directory",
                ));
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let builder = std::fs::DirBuilder::new();
                #[cfg(unix)]
                let mut builder = builder;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    builder.mode(0o700);
                }
                builder.create(&current)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(current.canonicalize()?)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_traversal() {
        for p in ["", "../escape", "/absolute", "a/../b"] {
            assert!(relative(Path::new(p)).is_err());
        }
        assert!(relative(Path::new("été/new file")).is_ok());
    }
}
