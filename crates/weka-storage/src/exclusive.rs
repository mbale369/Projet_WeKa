//! What a disk must be able to do, whatever its format: publish a file without
//! ever replacing another one, and hold a lock. Measured, not guessed by name.
use fs2::FileExt;
use std::{
    fs::{File, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
};
use weka_core::{Error, Result};

/// Publishes `temp` as `target`, never over an existing file. ext4 and similar
/// formats use a hard link and keep `temp`; exFAT and FAT have no hard links, so
/// `temp` is renamed with the kernel's "no replace" guarantee.
pub(crate) fn place(temp: &Path, target: &Path) -> Result<()> {
    match std::fs::hard_link(temp, target) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Err(e.into()),
        Err(link) => rename_new(temp, target).map_err(|rename| {
            if rename.kind() == ErrorKind::AlreadyExists {
                rename.into()
            } else {
                link.into()
            }
        }),
    }
}
#[cfg(target_os = "linux")]
fn rename_new(temp: &Path, target: &Path) -> std::io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(
        CWD,
        temp,
        CWD,
        target,
        RenameFlags::NOREPLACE,
    )?)
}
#[cfg(not(target_os = "linux"))]
fn rename_new(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}
/// Tries every guarantee in a new, empty folder and leaves it empty.
pub(crate) fn qualify(folder: &Path) -> Result<()> {
    let names = ["first", "second", "kept", "lock"].map(|n| folder.join(format!("weka-check-{n}")));
    let outcome = attempt(&names);
    for name in &names {
        let _ = std::fs::remove_file(name);
    }
    match outcome {
        Ok(true) => Ok(()),
        Err(e) if matches!(e.raw_os_error(), Some(28 | 30 | 5)) => Err(e.into()), // Full, read-only, failing.
        _ => Err(Error::new(
            "unsupported_volume",
            "This volume cannot protect backups from being replaced",
        )),
    }
}
fn attempt([first, second, kept, lock]: &[std::path::PathBuf; 4]) -> std::io::Result<bool> {
    for (path, text) in [(first, b"1"), (second, b"2")] {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(text)?;
        file.sync_all()?;
    }
    let placed = place(first, kept).is_ok();
    let refused = place(second, kept).is_err();
    let held = File::create(lock)?;
    held.try_lock_exclusive()?;
    let exclusive = File::open(lock)?.try_lock_exclusive().is_err();
    if let Some(folder) = kept.parent() {
        File::open(folder)?.sync_all()?;
    }
    Ok(placed && refused && exclusive && std::fs::read(kept)? == b"1")
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    fn folder() -> std::path::PathBuf {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.weka-test-runs")
            .join(format!("exclusive-{}", weka_core::id()));
        std::fs::create_dir_all(&path).unwrap();
        path
    }
    #[test]
    fn publishing_never_replaces_with_or_without_hard_links() {
        for publish in [
            |a: &Path, b: &Path| place(a, b).is_ok(),
            |a: &Path, b: &Path| rename_new(a, b).is_ok(),
        ] {
            let root = folder();
            let (one, two, target) = (root.join("one"), root.join("two"), root.join("target"));
            std::fs::write(&one, "one").unwrap();
            std::fs::write(&two, "two").unwrap();
            assert!(publish(&one, &target));
            assert!(!publish(&two, &target));
            assert_eq!(std::fs::read(&target).unwrap(), b"one");
            assert_eq!(std::fs::read(&two).unwrap(), b"two");
        }
    }
    #[test]
    fn the_disk_check_leaves_nothing_behind() {
        let root = folder();
        qualify(&root).unwrap();
        assert!(std::fs::read_dir(&root).unwrap().next().is_none());
    }
}
