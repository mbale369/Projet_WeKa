//! Disk signature: proves that this WeKa installation prepared this very disk.
//! It is a keyed BLAKE3 tag (one shared secret kept on this computer), not a
//! public-key certificate, and it does not encrypt or hide any backup.
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use weka_core::{Drive, Error, Result, Vault, VaultSession};

const LIMIT: u64 = 64 * 1024;
const FILE: &str = "signature.json";
const CONTEXT: &str = "weka disk signature v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureState {
    Valid,
    /// Prepared before signatures existed, or by the command line.
    Unsigned,
    /// Signed with a key this computer does not hold.
    OtherInstallation,
    /// Our key, but the signed identity does not match: copied or altered.
    Invalid,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signature {
    schema: u32,
    vault_id: String,
    volume_id: String,
    key_id: String,
    signed_at_ms: u64,
    tag: String,
}
pub struct DiskKey([u8; 32]);
impl DiskKey {
    fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("disk.key")
    }
    /// Existing key only; a missing key is not an error.
    pub fn load(data_dir: &Path) -> Result<Option<Self>> {
        let path = weka_security::child(data_dir, Path::new("disk.key"))?;
        let Some(text) = bounded(&path)? else {
            return Ok(None);
        };
        let hash = blake3::Hash::from_hex(text.trim())
            .map_err(|_| Error::new("disk_key", "Local disk key is unreadable"))?;
        Ok(Some(Self(*hash.as_bytes())))
    }
    pub fn load_or_create(data_dir: &Path) -> Result<Self> {
        if let Some(key) = Self::load(data_dir)? {
            return Ok(key);
        }
        // Four random v4 UUIDs carry 488 random bits, condensed to 256.
        let seed = (0..4).map(|_| weka_core::id()).collect::<String>();
        let key = blake3::derive_key("weka local disk key v1", seed.as_bytes());
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(Self::path(data_dir))?;
        file.write_all(blake3::Hash::from(key).to_hex().as_bytes())?;
        file.sync_all()?;
        File::open(data_dir)?.sync_all()?;
        Ok(Self(key))
    }
    fn id(&self) -> String {
        blake3::derive_key("weka disk key public id v1", &self.0)[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
    fn tag(&self, vault_id: &str, volume_id: &str, at: u64) -> Result<blake3::Hash> {
        let message = serde_json::to_vec(&(CONTEXT, vault_id, volume_id, at))?;
        Ok(blake3::keyed_hash(&self.0, &message))
    }
}
/// Small regular file only: a pipe or an endless file on a disk must not block WeKa.
pub(crate) fn bounded(path: &Path) -> Result<Option<String>> {
    if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err(Error::new("disk_signature", "Expected a regular file"));
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut text = String::new();
    if file.take(LIMIT + 1).read_to_string(&mut text).is_err() || text.len() as u64 > LIMIT {
        return Err(Error::new("disk_signature", "Unreadable signature data"));
    }
    Ok(Some(text))
}
/// Reads the signature found in `vault_path` on the volume seen right now.
pub fn inspect(
    key: Option<&DiskKey>,
    vault_path: &Path,
    vault_id: &str,
    live: &Drive,
) -> Result<SignatureState> {
    let path = weka_security::child(vault_path, Path::new(FILE))?;
    let Some(text) = bounded(&path)? else {
        return Ok(SignatureState::Unsigned);
    };
    let Ok(found) = serde_json::from_str::<Signature>(&text) else {
        return Ok(SignatureState::Invalid);
    };
    let Some(key) = key.filter(|key| key.id() == found.key_id) else {
        return Ok(SignatureState::OtherInstallation);
    };
    let expected = key.tag(vault_id, &live.volume_id, found.signed_at_ms)?;
    let tag_matches = blake3::Hash::from_hex(&found.tag).is_ok_and(|tag| tag == expected);
    Ok(
        if found.schema == 1
            && found.vault_id == vault_id
            && found.volume_id == live.volume_id
            && tag_matches
        {
            SignatureState::Valid
        } else {
            SignatureState::Invalid
        },
    )
}
/// Signs under the vault lock; replaces only WeKa's own signature file.
pub fn sign(key: &DiskKey, session: &dyn VaultSession, vault: &Vault) -> Result<()> {
    session.check()?;
    let signed_at_ms = weka_core::now_ms()?;
    let signature = Signature {
        schema: 1,
        vault_id: vault.id.clone(),
        volume_id: vault.drive.volume_id.clone(),
        key_id: key.id(),
        signed_at_ms,
        tag: key
            .tag(&vault.id, &vault.drive.volume_id, signed_at_ms)?
            .to_hex()
            .to_string(),
    };
    let temp = session.child(&PathBuf::from(format!(".{}.tmp", weka_core::id())))?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    file.write_all(&serde_json::to_vec_pretty(&signature)?)?;
    file.sync_all()?;
    session.check()?;
    std::fs::rename(&temp, session.child(Path::new(FILE))?)?;
    File::open(session.root())?.sync_all()?;
    session.check()
}
/// Finds a known disk mounted at another place. Only a valid signature allows it.
pub fn relocate(key: &DiskKey, vault: &Vault, drives: &[Drive]) -> Result<Option<Vault>> {
    let same = |d: &&Drive| {
        d.volume_id == vault.drive.volume_id
            && d.filesystem == vault.drive.filesystem
            && d.external
            && !d.read_only
    };
    let mut candidates = drives.iter().filter(same);
    let (Some(live), None) = (candidates.next(), candidates.next()) else {
        return Ok(None); // Absent, or ambiguous: two volumes claim one identity.
    };
    if live.mount_root == vault.drive.mount_root {
        return Ok(None);
    }
    let Some(name) = vault.path.file_name() else {
        return Ok(None);
    };
    let path = weka_security::child(&live.mount_root, Path::new(name))?;
    let Some(text) = bounded(&weka_security::child(&path, Path::new("vault.json"))?)? else {
        return Ok(None);
    };
    let stored: Vault = serde_json::from_str(&text)?;
    if stored.id != vault.id || inspect(Some(key), &path, &vault.id, live)? != SignatureState::Valid
    {
        return Ok(None);
    }
    Ok(Some(Vault {
        path,
        drive: live.clone(),
        ..vault.clone()
    }))
}
