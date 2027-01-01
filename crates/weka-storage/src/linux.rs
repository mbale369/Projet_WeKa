use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};
use weka_core::{Drive, DriveProvider, Error, Result};
use zbus::{OwnedObjectPath, OwnedVariant};
pub struct LinuxDrives;
fn bus(_: zbus::Error) -> Error {
    Error::new(
        "drive_unavailable",
        "UDisks2 unavailable or invalid response",
    )
}
/// Folders of the running system: the disk holding one is never a second disk.
const SYSTEM: [&str; 7] = ["/", "/home", "/usr", "/var", "/opt", "/boot", "/boot/efi"];
/// A disk that can be unplugged, or another physical disk than the system's.
/// When the system disk is unknown (encrypted or LVM), only the former counts.
fn external(bus: &str, removable: bool, drive: &str, system: &HashSet<String>) -> bool {
    drive != "/"
        && (removable
            || ["usb", "sdio", "ieee1394"].contains(&bus)
            || !system.contains("/") && !system.is_empty() && !system.contains(drive))
}
/// The device may be writable while its mount is not: an unclean NTFS or exFAT.
fn mounted_read_only(root: &Path) -> bool {
    rustix::fs::statvfs(root)
        .is_ok_and(|v| v.f_flag.contains(rustix::fs::StatVfsMountFlags::RDONLY))
}
type Properties = HashMap<String, OwnedVariant>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;
fn value<T: TryFrom<OwnedVariant>>(from: &Properties, name: &str) -> Option<T> {
    T::try_from(from.get(name)?.try_clone().ok()?).ok()
}
/// One answer describes every disk at one instant. Asking disk by disk would fail
/// whenever an unrelated disk is plugged or removed between two questions.
fn volumes(objects: &Objects, read_only: impl Fn(&Path) -> bool) -> Vec<Drive> {
    let mut system = HashSet::new();
    let mut found = Vec::new();
    for interfaces in objects.values() {
        let (Some(block), Some(fs)) = (
            interfaces.get("org.freedesktop.UDisks2.Block"),
            interfaces.get("org.freedesktop.UDisks2.Filesystem"),
        ) else {
            continue;
        };
        let (Some(volume_id), Some(mounts), Some(drive), Some(device_id)) = (
            value::<String>(block, "IdUUID").filter(|id| !id.is_empty()),
            value::<Vec<Vec<u8>>>(fs, "MountPoints"),
            value::<OwnedObjectPath>(block, "Drive"),
            value::<u64>(block, "DeviceNumber"),
        ) else {
            continue;
        };
        let (Some(filesystem), Some(device_read_only)) = (
            value::<String>(block, "IdType"),
            value::<bool>(block, "ReadOnly"),
        ) else {
            continue;
        };
        for mut mount in mounts {
            if mount.last() == Some(&0) {
                mount.pop();
            }
            use std::os::unix::ffi::OsStringExt;
            let mount_root = PathBuf::from(std::ffi::OsString::from_vec(mount));
            if !mount_root.is_absolute() {
                continue;
            }
            if SYSTEM.iter().any(|p| mount_root == Path::new(p)) {
                system.insert(drive.to_string());
            }
            let volume = Drive {
                volume_id: volume_id.clone(),
                read_only: device_read_only || read_only(&mount_root),
                mount_root,
                device_id,
                filesystem: filesystem.clone(),
                external: false,
            };
            found.push((volume, drive.clone()));
        }
    }
    let mut result = found
        .into_iter()
        .map(|(volume, path)| {
            let drive = objects
                .get(&path)
                .and_then(|o| o.get("org.freedesktop.UDisks2.Drive"));
            let bus = drive.and_then(|d| value::<String>(d, "ConnectionBus"));
            let removable = drive.and_then(|d| value::<bool>(d, "Removable"));
            Drive {
                external: drive.is_some()
                    && external(
                        &bus.unwrap_or_default(),
                        removable.unwrap_or_default(),
                        path.as_str(),
                        &system,
                    ),
                ..volume
            }
        })
        .collect::<Vec<_>>();
    result.sort_by(|a, b| a.mount_root.cmp(&b.mount_root));
    result
}
impl DriveProvider for LinuxDrives {
    fn available_space(&self, root: &Path) -> Result<u64> {
        Ok(fs2::available_space(root)?)
    }
    fn drives(&self) -> Result<Vec<Drive>> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let objects: Objects = rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                let conn = zbus::connection::Builder::system()
                    .method_timeout(Duration::from_secs(4))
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
                manager.call("GetManagedObjects", &()).await.map_err(bus)
            })
            .await
            .map_err(|_| Error::new("drive_timeout", "UDisks2 probe exceeded 5 seconds"))?
        })?;
        Ok(volumes(&objects, mounted_read_only))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_second_disk_counts_but_never_the_system_one() {
        let system = HashSet::from(["/drives/main".to_string()]);
        assert!(external("usb", false, "/drives/key", &system));
        assert!(external("sdio", false, "/drives/card", &system));
        assert!(external("", false, "/drives/second", &system));
        assert!(!external("", false, "/drives/main", &system));
        assert!(!external("", false, "/", &system));
        // Encrypted or LVM system: its physical disk is unknown, so stay careful.
        for unknown in [HashSet::new(), HashSet::from(["/".to_string()])] {
            assert!(!external("", false, "/drives/second", &unknown));
            assert!(external("usb", false, "/drives/key", &unknown));
        }
    }
    fn of(values: Vec<(&str, zbus::Variant<'_>)>) -> Properties {
        values
            .into_iter()
            .map(|(name, v)| (name.to_owned(), OwnedVariant::try_from(v).unwrap()))
            .collect()
    }
    fn disk(objects: &mut Objects, name: &str, mount: &str, bus: &str) {
        let drive = OwnedObjectPath::try_from(format!("/drives/{name}")).unwrap();
        let block = of(vec![
            ("IdUUID", name.into()),
            ("IdType", "exfat".into()),
            ("ReadOnly", false.into()),
            ("DeviceNumber", 7u64.into()),
            ("Drive", drive.clone().into_inner().into()),
        ]);
        let mounts = vec![[mount.as_bytes(), &[0]].concat()];
        objects.insert(
            OwnedObjectPath::try_from(format!("/blocks/{name}")).unwrap(),
            HashMap::from([
                ("org.freedesktop.UDisks2.Block".to_owned(), block),
                (
                    "org.freedesktop.UDisks2.Filesystem".to_owned(),
                    of(vec![("MountPoints", mounts.into())]),
                ),
            ]),
        );
        objects.insert(
            drive,
            HashMap::from([(
                "org.freedesktop.UDisks2.Drive".to_owned(),
                of(vec![
                    ("ConnectionBus", bus.into()),
                    ("Removable", false.into()),
                ]),
            )]),
        );
    }
    #[test]
    fn a_half_removed_disk_does_not_hide_the_others() {
        let mut objects = Objects::new();
        disk(&mut objects, "main", "/", "");
        disk(&mut objects, "card", "/media/card", "sdio");
        disk(&mut objects, "leaving", "/media/leaving", "usb");
        // The other disk vanishes: its drive is gone and its block is incomplete.
        objects.remove(&OwnedObjectPath::try_from("/drives/leaving").unwrap());
        let leaving = OwnedObjectPath::try_from("/blocks/leaving").unwrap();
        objects
            .get_mut(&leaving)
            .and_then(|o| o.get_mut("org.freedesktop.UDisks2.Block"))
            .unwrap()
            .remove("IdUUID");
        let seen = volumes(&objects, |root| root == Path::new("/media/card"));
        assert_eq!(seen.len(), 2);
        assert!(!seen[0].external && !seen[0].read_only);
        assert!(seen[1].external && seen[1].read_only);
        assert_eq!(seen[1].filesystem, "exfat");
    }
}
