//! Portable path policy, with safe wrappers for native handle identity.
use std::{
    fs::Metadata,
    path::{Path, PathBuf},
};
use weka_core::{Error, Result};
pub fn is_link_or_reparse(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
/// Mounted Windows drive root only. Network/device namespaces are not accepted.
pub fn windows_drive_root(value: &str) -> Result<String> {
    let b = value.as_bytes();
    if b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
        Ok(format!("{}:\\", (b[0] as char).to_ascii_uppercase()))
    } else {
        Err(Error::new(
            "unsafe_path",
            "A local drive-letter root is required",
        ))
    }
}
#[cfg(windows)]
pub(crate) fn validate_windows_local_path(path: &Path) -> Result<()> {
    use std::path::{Component, Prefix};
    match path.components().next() {
        Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) =>
        {
            Ok(())
        }
        _ => Err(Error::new(
            "unsafe_path",
            "UNC and device namespaces are not authorized",
        )),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIdentity {
    pub device: u64,
    pub file: u64,
}
pub fn file_identity(path: &Path) -> Result<FileIdentity> {
    let path = crate::no_symlinks(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = path.metadata()?;
        Ok(FileIdentity {
            device: m.dev(),
            file: m.ino(),
        })
    }
    #[cfg(all(windows, feature = "native-candidates"))]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(7)
            .custom_flags(0x02000000 | 0x00200000)
            .open(path)?;
        let info = winapi_util::file::information(&file)?;
        if info.file_attributes() & 0x400 != 0 {
            return Err(Error::new("symlink", "Reparse point identity refused"));
        }
        Ok(FileIdentity {
            device: info.volume_serial_number(),
            file: info.file_index(),
        })
    }
    #[cfg(not(any(unix, all(windows, feature = "native-candidates"))))]
    {
        let _ = path;
        Err(Error::new(
            "unsupported_platform",
            "Native file identity unavailable",
        ))
    }
}
fn data_candidate(
    platform: &str,
    home: Option<PathBuf>,
    xdg: Option<PathBuf>,
    local: Option<PathBuf>,
) -> Option<PathBuf> {
    match platform {
        "linux" => xdg
            .map(|p| p.join("weka"))
            .or_else(|| home.map(|p| p.join(".local/share/weka"))),
        "macos" => home.map(|p| p.join("Library/Application Support/WeKa")),
        "windows" => local.map(|p| p.join("WeKa")),
        _ => None,
    }
}
pub fn default_data_dir() -> Result<PathBuf> {
    let result = data_candidate(
        std::env::consts::OS,
        std::env::var_os("HOME").map(PathBuf::from),
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    )
    .ok_or_else(|| {
        Error::new(
            "data_dir",
            "Explicit data directory or native user-data environment required",
        )
    })?;
    if !result.is_absolute() {
        return Err(Error::new(
            "unsafe_path",
            "Native user-data directory must be absolute",
        ));
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drive_roots_reject_network_relative_and_device_syntax() {
        assert_eq!(windows_drive_root("e:\\").unwrap(), "E:\\");
        for p in [
            "E:",
            "E:relative",
            "\\\\host\\share",
            "\\\\?\\GLOBALROOT\\Device\\x",
            "/mnt/disk",
            "E:\\nested",
        ] {
            assert!(windows_drive_root(p).is_err());
        }
    }
    #[test]
    fn data_location_policy_uses_native_conventions_without_changing_environment() {
        let home = PathBuf::from("/synthetic/home");
        let xdg = PathBuf::from("/synthetic/xdg");
        let local = PathBuf::from("/synthetic/local");
        assert_eq!(
            data_candidate(
                "linux",
                Some(home.clone()),
                Some(xdg.clone()),
                Some(local.clone())
            )
            .unwrap(),
            xdg.join("weka")
        );
        assert_eq!(
            data_candidate(
                "macos",
                Some(home.clone()),
                Some(xdg.clone()),
                Some(local.clone())
            )
            .unwrap(),
            home.join("Library/Application Support/WeKa")
        );
        assert_eq!(
            data_candidate("windows", Some(home), Some(xdg), Some(local.clone())).unwrap(),
            local.join("WeKa")
        );
        assert!(data_candidate("windows", None, None, None).is_none());
        assert!(data_candidate("unknown", None, None, None).is_none());
    }
    #[cfg(windows)]
    #[test]
    fn native_directory_creation_stays_blocked_before_acl_qualification() {
        let path = std::env::temp_dir().join(format!("weka-uncreated-{}", weka_core::id()));
        assert_eq!(
            crate::create_private_directories(&path).unwrap_err().code,
            "native_private_acl_unqualified"
        );
    }
}
