//! Candidate macOS discovery via diskutil's structured plist output; no shell.
use std::{
    ffi::{OsStr, OsString},
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Duration, Instant},
};
use weka_core::{Drive, DriveProvider, Error, Result};
pub struct MacOsDrives;
impl DriveProvider for MacOsDrives {
    fn drives(&self) -> Result<Vec<Drive>> {
        let env = vec![(
            OsString::from("PATH"),
            OsString::from("/usr/bin:/bin:/usr/sbin:/sbin"),
        )];
        let binary = Path::new("/usr/sbin/diskutil");
        let start = Instant::now();
        let total = Duration::from_secs(20);
        let listed = crate::native_process::run(
            binary,
            &[OsStr::new("list"), OsStr::new("-plist")],
            &env,
            total,
        )?;
        let mut drives = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for device in crate::native_records::parse_macos_devices(&listed)? {
            let remaining = total.checked_sub(start.elapsed()).ok_or_else(|| {
                Error::new("native_timeout", "Native disk discovery deadline exceeded")
            })?;
            let node = format!("/dev/{device}");
            let out = crate::native_process::run(
                binary,
                &[OsStr::new("info"), OsStr::new("-plist"), OsStr::new(&node)],
                &env,
                remaining,
            )?;
            if let Some(record) = crate::native_records::parse_macos_info(&out, &device)? {
                let root = weka_security::no_symlinks(Path::new(&record.mount_root))?;
                let identity = weka_security::file_identity(&root)?;
                if std::fs::metadata(&node)?.rdev() != identity.device {
                    return Err(Error::new(
                        "drive_changed",
                        "Mounted device identity differs from native device node",
                    ));
                }
                if !seen.insert(record.volume_id.clone()) {
                    return Err(Error::new(
                        "native_metadata",
                        "Duplicate mounted native volume identity",
                    ));
                }
                drives.push(Drive {
                    volume_id: record.volume_id,
                    mount_root: root,
                    device_id: identity.device,
                    filesystem: record.filesystem,
                    external: record.external,
                    read_only: record.read_only,
                });
            }
        }
        Ok(drives)
    }
    fn available_space(&self, path: &Path) -> Result<u64> {
        Ok(fs2::available_space(weka_security::no_symlinks(path)?)?)
    }
}
