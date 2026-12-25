//! Native provider factory. Unsupported targets must not look like an empty disk list.
use std::path::Path;
use weka_core::{Drive, DriveProvider, Error, Result};

#[derive(Clone, Copy)]
pub struct NativeDrives;

fn qualified_platform(platform: &str) -> Result<()> {
    if platform == "linux"
        || cfg!(feature = "native-candidates") && matches!(platform, "windows" | "macos")
    {
        Ok(())
    } else {
        Err(Error::new(
            "unsupported_platform",
            "Native volume discovery is not qualified for this platform",
        ))
    }
}
pub fn native_drives() -> Result<NativeDrives> {
    qualified_platform(std::env::consts::OS)?;
    Ok(NativeDrives)
}
impl DriveProvider for NativeDrives {
    fn drives(&self) -> Result<Vec<Drive>> {
        #[cfg(target_os = "linux")]
        {
            crate::LinuxDrives.drives()
        }
        #[cfg(all(feature = "native-candidates", target_os = "windows"))]
        {
            crate::windows::WindowsDrives.drives()
        }
        #[cfg(all(feature = "native-candidates", target_os = "macos"))]
        {
            crate::macos::MacOsDrives.drives()
        }
        #[cfg(not(any(
            target_os = "linux",
            all(
                feature = "native-candidates",
                any(target_os = "windows", target_os = "macos")
            )
        )))]
        {
            Err(Error::new(
                "unsupported_platform",
                "Native volume discovery unavailable",
            ))
        }
    }
    fn available_space(&self, path: &Path) -> Result<u64> {
        #[cfg(target_os = "linux")]
        {
            crate::LinuxDrives.available_space(path)
        }
        #[cfg(all(feature = "native-candidates", target_os = "windows"))]
        {
            crate::windows::WindowsDrives.available_space(path)
        }
        #[cfg(all(feature = "native-candidates", target_os = "macos"))]
        {
            crate::macos::MacOsDrives.available_space(path)
        }
        #[cfg(not(any(
            target_os = "linux",
            all(
                feature = "native-candidates",
                any(target_os = "windows", target_os = "macos")
            )
        )))]
        {
            let _ = path;
            Err(Error::new(
                "unsupported_platform",
                "Native space accounting unavailable",
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsupported_selection_refuses_instead_of_fabricating_devices() {
        assert!(qualified_platform("linux").is_ok());
        for platform in ["windows", "macos"] {
            if cfg!(feature = "native-candidates") {
                assert!(qualified_platform(platform).is_ok());
                continue;
            }
            assert_eq!(
                qualified_platform(platform).unwrap_err().code,
                "unsupported_platform"
            );
        }
        assert_eq!(
            qualified_platform("unknown").unwrap_err().code,
            "unsupported_platform"
        );
    }
}
