//! Mounted-volume identity, native Linux discovery and interprocess vault lock.
mod exclusive;
#[cfg(target_os = "linux")]
pub mod folder_picker;
#[cfg(all(feature = "native-candidates", target_os = "macos"))]
mod macos;
mod native;
#[cfg(all(
    feature = "native-candidates",
    any(target_os = "windows", target_os = "macos")
))]
mod native_process;
pub mod native_records;
pub mod signature;
#[cfg(all(feature = "native-candidates", target_os = "windows"))]
mod windows;
pub use native::{NativeDrives, native_drives};
#[cfg(target_os = "linux")]
mod linux;
use fs2::FileExt;
#[cfg(target_os = "linux")]
pub use linux::LinuxDrives;
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use weka_core::{Drive, DriveProvider, Error, Result, Storage, Vault, VaultSession, Version};

pub struct VaultStorage<P> {
    pub provider: P,
}

/// Exact match, device number included: one operation on one continuous mount.
fn validate<P: DriveProvider>(provider: &P, expected: &Drive) -> Result<()> {
    live_drive(provider, expected, Drive::eq).map(|_| ())
}
/// Current mount of the expected volume, once every safety check has passed.
fn live_drive<P: DriveProvider>(
    provider: &P,
    expected: &Drive,
    matches: fn(&Drive, &Drive) -> bool,
) -> Result<Drive> {
    if !cfg!(target_os = "linux") {
        return Err(Error::new(
            "native_writes_unqualified",
            "Native vault writes remain blocked until directory pinning and native tests are qualified",
        ));
    }
    if expected.read_only || !expected.external || expected.volume_id.is_empty() {
        return Err(Error::new(
            "unsafe_volume",
            "Requires mounted external writable volume with native UUID",
        ));
    }
    let actual = provider
        .drives()?
        .into_iter()
        .find(|v| v.mount_root == expected.mount_root)
        .ok_or_else(|| Error::new("drive_absent", "Approved volume is not mounted"))?;
    if !matches(&actual, expected) {
        return Err(Error::new(
            "drive_changed",
            "Volume identity or capabilities changed",
        ));
    }
    weka_security::no_symlinks(&actual.mount_root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if actual.mount_root.metadata()?.dev() != actual.device_id {
            return Err(Error::new("drive_changed", "Mount device identity changed"));
        }
    }
    if provider.available_space(&actual.mount_root)? < 16 * 1024 * 1024 {
        return Err(Error::new("space", "Less than 16 MiB free; backup refused"));
    }
    Ok(actual)
}
impl<P: DriveProvider> Storage for VaultStorage<P> {
    fn initialize(&self, drive: &Drive, name: &str) -> Result<Vault> {
        validate(&self.provider, drive)?;
        if name.len() > 80
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            || name.is_empty()
        {
            return Err(Error::new(
                "invalid_name",
                "Vault name requires 1..80 ASCII letters/digits/-/_",
            ));
        }
        let path = weka_security::child(&drive.mount_root, Path::new(name))?;
        let mount_handle = File::open(&drive.mount_root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if mount_handle.metadata()?.dev() != drive.device_id {
                return Err(Error::new("drive_changed", "Opened mount identity changed"));
            }
        }
        validate(&self.provider, drive)?;
        let pinned_mount = pinned_directory(&mount_handle)?;
        let pinned_vault = pinned_mount.join(name);
        std::fs::create_dir(&pinned_vault)?;
        if let Err(error) = exclusive::qualify(&pinned_vault) {
            // Only the folder created just above, and only while it is empty.
            let _ = std::fs::remove_dir(&pinned_vault);
            return Err(error);
        }
        let vault = Vault {
            schema: 1,
            id: weka_core::id(),
            path,
            drive: drive.clone(),
        };
        for name in ["git", "manifests"] {
            std::fs::create_dir(pinned_vault.join(name))?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(pinned_vault.join("vault.json"))?;
        file.write_all(&serde_json::to_vec_pretty(&vault)?)?;
        file.sync_all()?;
        File::open(&pinned_vault)?.sync_all()?;
        mount_handle.sync_all()?;
        validate(&self.provider, drive)?;
        Ok(vault)
    }
    fn acquire<'a>(&'a self, vault: &Vault) -> Result<Box<dyn VaultSession + 'a>> {
        let live = live_drive(&self.provider, &vault.drive, Drive::is_same_volume)?;
        weka_security::no_symlinks(&vault.path)?;
        if vault.path.parent() != Some(vault.drive.mount_root.as_path()) {
            return Err(Error::new(
                "unsafe_path",
                "Vault must be direct child of approved mount",
            ));
        }
        let stored = stored_vault(&weka_security::child(&vault.path, Path::new("vault.json"))?)?;
        if stored.schema != 1
            || vault.schema != 1
            || stored.id != vault.id
            || !describes(&stored, vault)
        {
            return Err(Error::new(
                "vault_changed",
                "Vault metadata identity mismatch",
            ));
        }
        for p in ["git", "manifests", ".weka.lock"] {
            weka_security::child(&vault.path, Path::new(p))?;
        }
        if vault
            .path
            .join(".weka.lock")
            .symlink_metadata()
            .is_ok_and(|m| !m.is_file())
        {
            return Err(Error::new("vault_changed", "Vault lock is not a file"));
        }
        let directory = File::open(&vault.path)?;
        let root = pinned_directory(&directory)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(".weka.lock"))?;
        lock.try_lock_exclusive()
            .map_err(|_| Error::new("vault_busy", "Another process holds the vault lock"))?;
        let guard = Guard {
            provider: &self.provider,
            vault: vault.clone(),
            live,
            root,
            _directory: directory,
            _lock: lock,
        };
        guard.check()?;
        Ok(Box::new(guard))
    }
}
fn stored_vault(path: &Path) -> Result<Vault> {
    let text = signature::bounded(path)?
        .ok_or_else(|| Error::new("vault_changed", "Vault metadata missing"))?;
    Ok(serde_json::from_str(&text)?)
}
/// `vault.json` keeps the mount point of its first use. The catalogue may follow
/// the signed disk elsewhere, but volume, format and folder name never change.
fn describes(stored: &Vault, vault: &Vault) -> bool {
    stored.drive.volume_id == vault.drive.volume_id
        && stored.drive.filesystem == vault.drive.filesystem
        && stored.path.file_name() == vault.path.file_name()
}
struct Guard<'a, P> {
    provider: &'a P,
    vault: Vault,
    /// Mount observed at acquisition; a replug during the operation is refused.
    live: Drive,
    root: PathBuf,
    _directory: File,
    _lock: File,
}
impl<P> Drop for Guard<'_, P> {
    fn drop(&mut self) {
        // Release the flock explicitly even if another thread has just forked a
        // short-lived Git child that has not executed/closed its CLOEXEC fds yet.
        let _ = FileExt::unlock(&self._lock);
    }
}
fn pinned_directory(directory: &File) -> Result<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        Ok(PathBuf::from(format!(
            "/proc/{}/fd/{}",
            std::process::id(),
            directory.as_raw_fd()
        )))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = directory;
        Err(Error::new(
            "unsupported",
            "Pinned vault writing currently Linux-only",
        ))
    }
}
impl<P: DriveProvider> VaultSession for Guard<'_, P> {
    fn root(&self) -> &Path {
        &self.root
    }
    fn child(&self, relative: &Path) -> Result<PathBuf> {
        weka_security::relative(relative)?;
        let mut path = self.root.clone();
        for part in relative.components() {
            path.push(part);
            match path.symlink_metadata() {
                Ok(m) if weka_security::is_link_or_reparse(&m) => {
                    return Err(Error::new("symlink", "Vault descendant symlink refused"));
                }
                Ok(_) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(path)
    }
    fn check(&self) -> Result<()> {
        validate(self.provider, &self.live)?;
        let real = weka_security::no_symlinks(&self.vault.path)?;
        #[cfg(not(unix))]
        let _ = real; // No Windows write path is enabled; validate() rejects it first.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let now = real.metadata()?;
            let opened = self._directory.metadata()?;
            if now.dev() != opened.dev() || now.ino() != opened.ino() {
                return Err(Error::new("vault_changed", "Vault directory was replaced"));
            }
        }
        let stored = stored_vault(&self.child(Path::new("vault.json"))?)?;
        if stored.schema != 1 || stored.id != self.vault.id || !describes(&stored, &self.vault) {
            return Err(Error::new("vault_changed", "Vault identifier changed"));
        }
        Ok(())
    }
    fn publish(&self, version: &Version) -> Result<()> {
        self.check()?;
        weka_core::valid_id(&version.project_id)?;
        weka_core::valid_id(&version.id)?;
        let dir = self.child(&PathBuf::from("manifests").join(&version.project_id))?;
        if !dir.exists() {
            std::fs::create_dir(&dir)?;
        }
        let target = dir.join(format!("{}.json", version.id));
        let mut public = version.clone();
        if let Some(stamp) = &mut public.source_stamp {
            stamp.entries.clear();
        }
        let encoded = serde_json::to_vec_pretty(&public)?;
        if target.exists() {
            let existing = target.metadata()?;
            if existing.is_file()
                && existing.len() == encoded.len() as u64
                && std::fs::read(&target)? == encoded
            {
                return self.check();
            }
            return Err(Error::new(
                "manifest_exists",
                "Immutable manifest already exists",
            ));
        }
        let temp = dir.join(format!(".{}.tmp", weka_core::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(&encoded)?;
        file.sync_all()?;
        self.check()?;
        exclusive::place(&temp, &target)?;
        File::open(&dir)?.sync_all()?;
        self.check()
    }
}

#[cfg(all(test, not(target_os = "linux")))]
mod native_write_tests {
    use super::*;
    struct NoQuery;
    impl DriveProvider for NoQuery {
        fn drives(&self) -> Result<Vec<Drive>> {
            panic!("Unqualified writes must be refused before native queries")
        }
        fn available_space(&self, _: &Path) -> Result<u64> {
            panic!("Unqualified writes must not query a target")
        }
    }
    #[test]
    fn native_writes_fail_before_any_target_access() {
        let drive = Drive {
            volume_id: "unqualified".into(),
            mount_root: std::env::temp_dir().join("unaccessed-weka-native-test"),
            device_id: 0,
            filesystem: "ntfs".into(),
            external: true,
            read_only: false,
        };
        assert_eq!(
            VaultStorage { provider: NoQuery }
                .initialize(&drive, "never-created")
                .unwrap_err()
                .code,
            "native_writes_unqualified"
        );
    }
}
