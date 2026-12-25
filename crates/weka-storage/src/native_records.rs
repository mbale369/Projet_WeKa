//! Bounded native metadata codecs. Records are observations, not write authorization.
use serde::Deserialize;
use std::io::Cursor;
use weka_core::{Error, Result};

const MAX_BYTES: usize = 1024 * 1024;
const MAX_VOLUMES: usize = 256;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeVolumeRecord {
    pub volume_id: String,
    pub mount_root: String,
    pub device_hint: Option<u64>,
    pub filesystem: String,
    pub external: bool,
    pub read_only: bool,
}
fn invalid() -> Error {
    Error::new(
        "native_metadata",
        "Native volume metadata is incomplete or invalid",
    )
}
fn bounded(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_BYTES {
        Err(Error::new(
            "native_limit",
            "Native volume response exceeds one MiB",
        ))
    } else {
        Ok(())
    }
}
fn uuid(value: &str) -> Result<String> {
    let value = value.to_ascii_lowercase();
    weka_core::valid_id(&value).map_err(|_| invalid())?;
    if value.bytes().all(|b| b == b'0' || b == b'-') {
        return Err(invalid());
    }
    Ok(value)
}
fn filesystem(value: &str) -> Result<String> {
    if value.is_empty() || value.len() > 64 || value.chars().any(char::is_control) {
        return Err(invalid());
    }
    Ok(match value.to_ascii_lowercase().as_str() {
        "apfs" | "case-sensitive apfs" => "apfs".into(),
        "journaled hfs+" | "case-sensitive journaled hfs+" | "hfs+" => "hfsplus".into(),
        "ms-dos fat32" | "fat32" => "vfat".into(),
        other => other.to_owned(),
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WindowsReply {
    volume_id: String,
    mount_root: String,
    device_id: u64,
    filesystem: String,
    external: bool,
    read_only: bool,
}
pub fn parse_windows_volumes(bytes: &[u8]) -> Result<Vec<NativeVolumeRecord>> {
    bounded(bytes)?;
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let values: Vec<WindowsReply> = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if values.len() > MAX_VOLUMES {
        return Err(Error::new("native_limit", "Too many native volumes"));
    }
    let mut ids = std::collections::HashSet::new();
    let mut roots = std::collections::HashSet::new();
    values
        .into_iter()
        .map(|v| {
            let guid = v
                .volume_id
                .strip_prefix("\\\\?\\Volume{")
                .and_then(|s| s.strip_suffix("}\\"))
                .ok_or_else(invalid)?;
            let volume_id = format!("windows:{}", uuid(guid)?);
            let mount_root = weka_security::windows_drive_root(&v.mount_root)?;
            if v.device_id == 0
                || v.device_id > u32::MAX as u64
                || !ids.insert(volume_id.clone())
                || !roots.insert(mount_root.clone())
            {
                return Err(invalid());
            }
            Ok(NativeVolumeRecord {
                volume_id,
                mount_root,
                device_hint: Some(v.device_id),
                filesystem: filesystem(&v.filesystem)?,
                external: v.external,
                read_only: v.read_only,
            })
        })
        .collect()
}
pub fn valid_macos_device(value: &str) -> bool {
    value.strip_prefix("disk").is_some_and(|rest| {
        !rest.is_empty()
            && rest.len() < 49
            && rest
                .split('s')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    })
}
pub fn parse_macos_devices(bytes: &[u8]) -> Result<Vec<String>> {
    bounded(bytes)?;
    let value = plist::Value::from_reader(Cursor::new(bytes)).map_err(|_| invalid())?;
    let array = value
        .as_dictionary()
        .and_then(|d| d.get("AllDisks"))
        .and_then(plist::Value::as_array)
        .ok_or_else(invalid)?;
    if array.len() > MAX_VOLUMES {
        return Err(Error::new("native_limit", "Too many native disks"));
    }
    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in array {
        let device = item.as_string().ok_or_else(invalid)?;
        if !valid_macos_device(device) || !seen.insert(device.to_owned()) {
            return Err(invalid());
        }
        result.push(device.to_owned());
    }
    Ok(result)
}
pub fn parse_macos_info(bytes: &[u8], expected_device: &str) -> Result<Option<NativeVolumeRecord>> {
    bounded(bytes)?;
    if !valid_macos_device(expected_device) {
        return Err(invalid());
    }
    let value = plist::Value::from_reader(Cursor::new(bytes)).map_err(|_| invalid())?;
    let d = value.as_dictionary().ok_or_else(invalid)?;
    if d.get("DeviceIdentifier").and_then(plist::Value::as_string) != Some(expected_device) {
        return Err(Error::new(
            "drive_changed",
            "Native device response does not match requested device",
        ));
    }
    let Some(mount) = d
        .get("MountPoint")
        .and_then(plist::Value::as_string)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    let path = std::path::Path::new(mount);
    if !mount.starts_with('/')
        || mount.len() > 4096
        || mount.chars().any(char::is_control)
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(invalid());
    }
    let volume_id = format!(
        "macos:{}",
        uuid(
            d.get("VolumeUUID")
                .and_then(plist::Value::as_string)
                .ok_or_else(invalid)?
        )?
    );
    let internal = d
        .get("Internal")
        .and_then(plist::Value::as_boolean)
        .ok_or_else(invalid)?;
    let ro = d
        .get("ReadOnlyVolume")
        .and_then(plist::Value::as_boolean)
        .or_else(|| {
            d.get("Writable")
                .and_then(plist::Value::as_boolean)
                .map(|v| !v)
        })
        .ok_or_else(invalid)?;
    let media_ro = d
        .get("ReadOnlyMedia")
        .and_then(plist::Value::as_boolean)
        .or_else(|| {
            d.get("WritableMedia")
                .and_then(plist::Value::as_boolean)
                .map(|v| !v)
        })
        .ok_or_else(invalid)?;
    let fs = d
        .get("FilesystemType")
        .or_else(|| d.get("FileSystemType"))
        .or_else(|| d.get("FileSystemPersonality"))
        .and_then(plist::Value::as_string)
        .ok_or_else(invalid)?;
    Ok(Some(NativeVolumeRecord {
        volume_id,
        mount_root: mount.into(),
        device_hint: None,
        filesystem: filesystem(fs)?,
        external: !internal,
        read_only: ro || media_ro,
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_identity_and_strict_fields_are_not_guessed() {
        let input=br#"[{"volume_id":"\\\\?\\Volume{a3333333-1111-4111-8111-111111111111}\\","mount_root":"e:\\","device_id":42,"filesystem":"NTFS","external":true,"read_only":false}]"#;
        let rows = parse_windows_volumes(input).unwrap();
        assert_eq!(rows[0].mount_root, "E:\\");
        assert!(rows[0].external);
        assert_eq!(rows[0].filesystem, "ntfs");
        let malformed = String::from_utf8(input.to_vec())
            .unwrap()
            .replace("42", "0");
        assert!(parse_windows_volumes(malformed.as_bytes()).is_err());
        assert!(parse_windows_volumes(br#"[{"mount_root":"E:\\"}]"#).is_err());
        assert!(parse_windows_volumes(&vec![b' '; MAX_BYTES + 1]).is_err());
    }
    #[test]
    fn macos_device_arguments_are_strict_and_unmounted_is_explicit() {
        for id in ["disk2", "disk2s1", "disk3s1s1"] {
            assert!(valid_macos_device(id));
        }
        for id in [
            "disk",
            "disk2;touch",
            "../disk1",
            "rdisk2",
            "disk1ss2",
            "disk1\n",
        ] {
            assert!(!valid_macos_device(id));
        }
        let devices=br#"<?xml version="1.0"?><plist version="1.0"><dict><key>AllDisks</key><array><string>disk2s1</string></array></dict></plist>"#;
        assert_eq!(parse_macos_devices(devices).unwrap(), vec!["disk2s1"]);
        let info=br#"<?xml version="1.0"?><plist version="1.0"><dict><key>DeviceIdentifier</key><string>disk2s1</string><key>MountPoint</key><string>/Volumes/Test</string><key>VolumeUUID</key><string>a3333333-1111-4111-8111-111111111111</string><key>Internal</key><false/><key>ReadOnlyVolume</key><false/><key>ReadOnlyMedia</key><true/><key>FilesystemType</key><string>apfs</string></dict></plist>"#;
        let row = parse_macos_info(info, "disk2s1").unwrap().unwrap();
        assert!(row.external && row.read_only);
        assert_eq!(row.filesystem, "apfs");
        assert!(parse_macos_info(info, "disk2s2").is_err());
        let unmounted=br#"<plist version="1.0"><dict><key>DeviceIdentifier</key><string>disk2</string></dict></plist>"#;
        assert!(parse_macos_info(unmounted, "disk2").unwrap().is_none());
    }
}
