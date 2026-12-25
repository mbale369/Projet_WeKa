//! Candidate Windows discovery, using a fixed local PowerShell query and safe handle checks.
use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    time::Duration,
};
use weka_core::{Drive, DriveProvider, Error, Result};
pub struct WindowsDrives;
const QUERY: &str = r#"$ErrorActionPreference='Stop';[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false);$items=@(Get-CimInstance -ClassName Win32_Volume | Where-Object { $_.DriveLetter -and $_.FileSystem -and ($_.DriveType -eq 2 -or $_.DriveType -eq 3) } | ForEach-Object { $v=$_;$p=Get-Partition -DriveLetter $v.DriveLetter.Substring(0,1);$d=Get-Disk -Number $p.DiskNumber;[pscustomobject]@{volume_id=[string]$v.DeviceID;mount_root=([string]$v.DriveLetter+'\');device_id=[uint64]$v.SerialNumber;filesystem=[string]$v.FileSystem;external=[bool]($v.DriveType -eq 2 -or [string]$d.BusType -in @('USB','SD','MMC','1394'));read_only=[bool]($d.IsReadOnly -or $p.IsReadOnly -or $d.IsOffline)}});ConvertTo-Json -InputObject @($items) -Compress -Depth 4"#;
impl DriveProvider for WindowsDrives {
    fn drives(&self) -> Result<Vec<Drive>> {
        let system = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or_else(|| {
                Error::new(
                    "native_missing",
                    "SystemRoot is required for native system tool selection",
                )
            })?;
        let system = weka_security::no_symlinks(&system)?;
        let binary = system
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        let env = vec![
            (
                OsString::from("SystemRoot"),
                system.clone().into_os_string(),
            ),
            (OsString::from("WINDIR"), system.clone().into_os_string()),
            (
                OsString::from("PATH"),
                system.join("System32").into_os_string(),
            ),
        ];
        let out = crate::native_process::run(
            &binary,
            &[
                OsStr::new("-NoLogo"),
                OsStr::new("-NoProfile"),
                OsStr::new("-NonInteractive"),
                OsStr::new("-Command"),
                OsStr::new(QUERY),
            ],
            &env,
            Duration::from_secs(20),
        )?;
        crate::native_records::parse_windows_volumes(&out)?
            .into_iter()
            .map(|record| {
                let root = weka_security::no_symlinks(Path::new(&record.mount_root))?;
                let identity = weka_security::file_identity(&root)?;
                if record.device_hint != Some(identity.device) {
                    return Err(Error::new(
                        "drive_changed",
                        "Native volume serial changed during discovery",
                    ));
                }
                Ok(Drive {
                    volume_id: record.volume_id,
                    mount_root: root,
                    device_id: identity.device,
                    filesystem: record.filesystem,
                    external: record.external,
                    read_only: record.read_only,
                })
            })
            .collect()
    }
    fn available_space(&self, path: &Path) -> Result<u64> {
        Ok(fs2::available_space(weka_security::no_symlinks(path)?)?)
    }
}
