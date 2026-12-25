use std::{collections::HashMap, path::PathBuf, time::Duration};
use weka_core::{Drive, DriveProvider, Error, Result};
use zbus::{OwnedObjectPath, OwnedVariant};
pub struct LinuxDrives;
fn bus(_: zbus::Error) -> Error {
    Error::new(
        "drive_unavailable",
        "UDisks2 unavailable or invalid response",
    )
}
impl DriveProvider for LinuxDrives {
    fn available_space(&self, root: &std::path::Path) -> Result<u64> {
        Ok(fs2::available_space(root)?)
    }
    fn drives(&self) -> Result<Vec<Drive>> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                let conn = zbus::connection::Builder::system()
                    .method_timeout(Duration::from_secs(2))
                    .build()
                    .await
                    .map_err(bus)?;
                let manager = zbus::Proxy::new(
                    &conn,
                    "org.freedesktop.UDisks2",
                    "/org/freedesktop/UDisks2",
                    "org.freedesktop.DBus.ObjectManager",
                )
                .await
                .map_err(bus)?;
                type Objects =
                    HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedVariant>>>;
                let objects: Objects = manager.call("GetManagedObjects", &()).await.map_err(bus)?;
                let mut result = Vec::new();
                for (path, interfaces) in &objects {
                    if !interfaces.contains_key("org.freedesktop.UDisks2.Filesystem") {
                        continue;
                    }
                    let block = zbus::Proxy::new(
                        &conn,
                        "org.freedesktop.UDisks2",
                        path.clone(),
                        "org.freedesktop.UDisks2.Block",
                    )
                    .await
                    .map_err(bus)?;
                    let fs = zbus::Proxy::new(
                        &conn,
                        "org.freedesktop.UDisks2",
                        path.clone(),
                        "org.freedesktop.UDisks2.Filesystem",
                    )
                    .await
                    .map_err(bus)?;
                    let mounts: Vec<Vec<u8>> = fs.get_property("MountPoints").await.map_err(bus)?;
                    let volume_id: String = block.get_property("IdUUID").await.map_err(bus)?;
                    if volume_id.is_empty() {
                        continue;
                    }
                    let drive_path: OwnedObjectPath =
                        block.get_property("Drive").await.map_err(bus)?;
                    let mut external = false;
                    if drive_path.as_str() != "/" {
                        let drive = zbus::Proxy::new(
                            &conn,
                            "org.freedesktop.UDisks2",
                            drive_path,
                            "org.freedesktop.UDisks2.Drive",
                        )
                        .await
                        .map_err(bus)?;
                        let transport: String =
                            drive.get_property("ConnectionBus").await.map_err(bus)?;
                        let removable: bool = drive.get_property("Removable").await.map_err(bus)?;
                        external = transport == "usb" || removable;
                    }
                    for mut mount in mounts {
                        if mount.last() == Some(&0) {
                            mount.pop();
                        }
                        use std::os::unix::ffi::OsStringExt;
                        let mount_root = PathBuf::from(std::ffi::OsString::from_vec(mount));
                        if !mount_root.is_absolute() {
                            continue;
                        }
                        result.push(Drive {
                            volume_id: volume_id.clone(),
                            mount_root,
                            device_id: block.get_property("DeviceNumber").await.map_err(bus)?,
                            filesystem: block.get_property("IdType").await.map_err(bus)?,
                            read_only: block.get_property("ReadOnly").await.map_err(bus)?,
                            external,
                        });
                    }
                }
                result.sort_by(|a, b| a.mount_root.cmp(&b.mount_root));
                Ok(result)
            })
            .await
            .map_err(|_| Error::new("drive_timeout", "UDisks2 probe exceeded 5 seconds"))?
        })
    }
}
