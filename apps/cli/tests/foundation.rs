#![cfg(target_os = "linux")]
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use weka_core::{Catalog, Drive, DriveProvider, JobState, Result, Service, Storage};
use weka_storage::VaultStorage;

#[derive(Clone)]
struct Drives {
    current: Arc<Mutex<Vec<Drive>>>,
    free: Arc<AtomicU64>,
}
impl DriveProvider for Drives {
    fn drives(&self) -> Result<Vec<Drive>> {
        Ok(self.current.lock().unwrap().clone())
    }
    fn available_space(&self, _: &Path) -> Result<u64> {
        Ok(self.free.load(Ordering::SeqCst))
    }
}
type App = Service<
    weka_database::Database,
    weka_git::Git,
    weka_scanner::MetadataScanner,
    VaultStorage<Drives>,
>;

#[test]
fn approved_git_identity_is_checked_inside_the_core_capture() {
    let root = root();
    let volume = root.join("volume");
    fs::create_dir(&volume).unwrap();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    git(&source, &["init", "--initial-branch=main", "--template="]);
    fs::write(source.join("data.txt"), b"baseline").unwrap();
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "baseline"]);
    let drive = drive(&volume);
    let mut app = app(&root, provider(drive.clone()));
    let vault = app.initialize_vault(&drive, "vault").unwrap();
    let project = app
        .register("capture fixture".into(), source.clone())
        .unwrap();
    let expected =
        weka_core::source_fingerprint(&project, &app.scan(&project.id).unwrap().head, None)
            .unwrap();
    git(
        &source,
        &["commit", "--allow-empty", "-m", "changed after validation"],
    );
    assert_eq!(
        app.sync_named_checked(&project.id, &vault.id, true, "", Some(&expected))
            .unwrap_err()
            .code,
        "source_changed"
    );
    assert!(app.catalog.jobs().unwrap().is_empty());
    assert!(
        fs::read_dir(vault.path.join("git"))
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn approved_content_is_checked_at_snapshot_capture_even_with_equal_metadata() {
    use weka_core::{
        Project, ProjectMode, Secret, SnapshotArtifact, SnapshotEngine, SnapshotStats, SourceStamp,
        Vault, VaultSession, Version,
    };
    struct CaptureOnly;
    fn blocked<T>() -> Result<T> {
        Err(weka_core::Error::new(
            "unexpected_engine_call",
            "A stale plan must fail before creating artifacts",
        ))
    }
    impl SnapshotEngine for CaptureOnly {
        fn inspect_source(&self, p: &Project, h: bool) -> Result<SourceStamp> {
            weka_scanner::tree::inspect(p, h)
        }
        fn initialize(&self, _: &Vault, _: &dyn VaultSession, _: &Secret) -> Result<()> {
            blocked()
        }
        fn probe(&self, _: &Vault, _: &dyn VaultSession) -> Result<()> {
            blocked()
        }
        fn create(
            &self,
            _: &Project,
            _: &Vault,
            _: &dyn VaultSession,
            _: &Version,
        ) -> Result<SnapshotArtifact> {
            blocked()
        }
        fn find(
            &self,
            _: &Vault,
            _: &dyn VaultSession,
            _: &str,
        ) -> Result<Option<SnapshotArtifact>> {
            blocked()
        }
        fn verify(&self, _: &Vault, _: &dyn VaultSession, _: &SnapshotArtifact) -> Result<()> {
            blocked()
        }
        fn restore_to(
            &self,
            _: &Vault,
            _: &dyn VaultSession,
            _: &SnapshotArtifact,
            _: &Path,
        ) -> Result<()> {
            blocked()
        }
        fn stats(&self, _: &Vault, _: &dyn VaultSession) -> Result<SnapshotStats> {
            blocked()
        }
    }
    let root = root();
    let volume = root.join("volume");
    fs::create_dir(&volume).unwrap();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    let path = source.join("data.bin");
    fs::write(&path, b"hello").unwrap();
    let drive = drive(&volume);
    let mut app = app(&root, provider(drive.clone()));
    let vault = app.initialize_vault(&drive, "vault").unwrap();
    app.catalog.ensure_smart_schema(true).unwrap();
    let project = Project {
        id: weka_core::id(),
        name: "capture fixture".into(),
        path: source,
        mode: ProjectMode::Snapshot,
        archived: false,
        exclusions: vec![],
    };
    app.catalog.add_project(&project).unwrap();
    let before = weka_scanner::tree::inspect(&project, true).unwrap();
    let expected = weka_core::source_fingerprint(
        &project,
        &before.metadata_digest,
        before.content_digest.as_deref(),
    )
    .unwrap();
    let modified = path.metadata().unwrap().modified().unwrap();
    fs::write(&path, b"world").unwrap();
    fs::File::open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let after = weka_scanner::tree::inspect(&project, true).unwrap();
    assert_eq!(before.metadata_digest, after.metadata_digest);
    assert_ne!(before.content_digest, after.content_digest);
    assert_eq!(
        app.sync_snapshot_named_checked(
            &project.id,
            &vault.id,
            &CaptureOnly,
            true,
            "",
            Some(&expected)
        )
        .unwrap_err()
        .code,
        "source_changed"
    );
    assert!(app.catalog.jobs().unwrap().is_empty());
    assert!(app.catalog.versions(&project.id).unwrap().is_empty());
}
fn root() -> PathBuf {
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let runs = project.join(".weka-test-runs");
    if let Ok(meta) = runs.symlink_metadata() {
        assert!(!meta.file_type().is_symlink());
    }
    fs::create_dir_all(&runs).unwrap();
    let root = runs.join(format!("foundation-{}", weka_core::id()));
    fs::create_dir(&root).unwrap();
    root
}
fn drive(root: &Path) -> Drive {
    use std::os::unix::fs::MetadataExt;
    Drive {
        volume_id: "synthetic-native-volume".into(),
        mount_root: root.to_owned(),
        device_id: root.metadata().unwrap().dev(),
        filesystem: "ext4".into(),
        read_only: false,
        external: true,
    }
}
fn app(root: &Path, provider: Drives) -> App {
    Service {
        catalog: weka_database::Database::open(&root.join("catalog.sqlite")).unwrap(),
        git: weka_git::Git::new("/usr/bin/git".into()).unwrap(),
        scanner: weka_scanner::MetadataScanner,
        storage: VaultStorage { provider },
    }
}
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("/usr/bin/git")
        .current_dir(root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "user.name=WeKa fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "fixture Git failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn provider(drive: Drive) -> Drives {
    Drives {
        current: Arc::new(Mutex::new(vec![drive])),
        free: Arc::new(AtomicU64::new(64 * 1024 * 1024)),
    }
}

#[test]
fn real_git_catalogue_two_versions_and_restore() {
    let root = root();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    git(&source, &["init", "--initial-branch=main", "--template="]);
    fs::write(source.join("texte été.txt"), b"version 1\n").unwrap();
    let first = (0u8..=255).cycle().take(65536).collect::<Vec<_>>();
    fs::write(source.join("binary.bin"), &first).unwrap();
    fs::write(source.join("empty"), []).unwrap();
    fs::write(source.join("line\nbreak.txt"), b"newline filename").unwrap();
    fs::write(source.join(".gitignore"), b"ignored.log\n").unwrap();
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "fixture v1"]);
    let drive = drive(&root);
    let provider = provider(drive.clone());
    let mut app = app(&root, provider.clone());
    let project = app
        .register("Synthetic only".into(), source.clone())
        .unwrap();
    let vault = app.initialize_vault(&drive, "test-vault").unwrap();
    assert_eq!(
        app.sync(&project.id, &vault.id, false).unwrap_err().code,
        "confirmation_required"
    );
    assert!(app.catalog.jobs().unwrap().is_empty());
    let one = app.sync(&project.id, &vault.id, true).unwrap();
    assert!(one.state.is_verified());
    let duplicate = app.sync(&project.id, &vault.id, true).unwrap();
    assert_eq!(duplicate.version.id, one.version.id);
    assert_eq!(duplicate.id, one.id);
    assert_eq!(app.catalog.jobs().unwrap().len(), 1);
    fs::write(source.join("texte été.txt"), b"version 2\n").unwrap();
    fs::write(source.join("binary.bin"), b"binary version 2\0\xff").unwrap();
    fs::write(source.join("new file.txt"), b"new file").unwrap();
    fs::write(source.join("ignored.log"), b"synthetic excluded data").unwrap();
    let scan = app.scan(&project.id).unwrap();
    assert_eq!(scan.changes.len(), 3);
    assert_eq!(
        app.sync(&project.id, &vault.id, true).unwrap_err().code,
        "uncommitted_changes"
    );
    assert!(
        scan.changes
            .iter()
            .all(|c| c.path != Path::new("ignored.log"))
    );
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "fixture v2"]);
    let two = app.sync(&project.id, &vault.id, true).unwrap();
    assert_ne!(two.version.git_commit_id, one.version.git_commit_id);
    assert_eq!(app.catalog.versions(&project.id).unwrap().len(), 2);
    for (job, name, text, binary) in [
        (
            &one,
            "restore-1",
            b"version 1\n".as_slice(),
            first.as_slice(),
        ),
        (
            &two,
            "restore-2",
            b"version 2\n".as_slice(),
            b"binary version 2\0\xff".as_slice(),
        ),
    ] {
        let target = root.join(name);
        app.restore(&job.version.id, &target, true).unwrap();
        assert_eq!(fs::read(target.join("texte été.txt")).unwrap(), text);
        assert_eq!(fs::read(target.join("binary.bin")).unwrap(), binary);
        assert!(!target.join("ignored.log").exists());
        assert_eq!(
            app.restore(&job.version.id, &target, true)
                .unwrap_err()
                .code,
            "target_exists"
        );
    }
    assert_eq!(
        fs::read(source.join("texte été.txt")).unwrap(),
        b"version 2\n"
    );
    let reopened = weka_database::Database::open(&root.join("catalog.sqlite")).unwrap();
    assert_eq!(reopened.projects().unwrap().len(), 1);
    assert_eq!(reopened.versions(&project.id).unwrap().len(), 2);
    assert!(
        reopened
            .jobs()
            .unwrap()
            .iter()
            .all(|j| j.state == JobState::Verified)
    );
    provider.current.lock().unwrap().clear();
    assert_eq!(
        app.sync(&project.id, &vault.id, true).unwrap_err().code,
        "drive_absent"
    );
    assert_eq!(app.catalog.versions(&project.id).unwrap().len(), 2);
    assert_eq!(app.catalog.jobs().unwrap().len(), 2);
    assert_eq!(
        fs::read(source.join("texte été.txt")).unwrap(),
        b"version 2\n"
    );
}

#[test]
fn volume_replacement_low_space_symlinks_and_lock() {
    let root = root();
    let drive = drive(&root);
    let provider = provider(drive.clone());
    let storage = VaultStorage {
        provider: provider.clone(),
    };
    let vault = storage.initialize(&drive, "vault").unwrap();
    let guard = storage.acquire(&vault).unwrap();
    assert_eq!(storage.acquire(&vault).err().unwrap().code, "vault_busy");
    assert_eq!(
        guard.child(Path::new("../escape")).unwrap_err().code,
        "unsafe_path"
    );
    let outside = root.join("outside");
    fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, vault.path.join("git/redirect")).unwrap();
    assert_eq!(
        guard
            .child(Path::new("git/redirect/file"))
            .unwrap_err()
            .code,
        "symlink"
    );
    provider.free.store(0, Ordering::SeqCst);
    assert_eq!(guard.check().unwrap_err().code, "space");
    provider.free.store(64 * 1024 * 1024, Ordering::SeqCst);
    provider.current.lock().unwrap()[0].volume_id = "replacement".into();
    assert_eq!(guard.check().unwrap_err().code, "drive_changed");
    provider.current.lock().unwrap()[0] = drive.clone();
    provider.current.lock().unwrap()[0].read_only = true;
    assert_eq!(guard.check().unwrap_err().code, "drive_changed");
    provider.current.lock().unwrap()[0] = drive;
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "lock_child"])
        .env("WEKA_LOCK_TEST_ROOT", &root)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        fs::read(root.join("child-lock-result")).unwrap(),
        b"vault_busy"
    );
    drop(guard);
    if let Err(error) = storage.acquire(&vault) {
        panic!("lock not released after guard drop: {error}");
    }
}

#[test]
#[ignore = "only executed as child of volume_replacement_low_space_symlinks_and_lock"]
fn lock_child() {
    let root =
        PathBuf::from(std::env::var_os("WEKA_LOCK_TEST_ROOT").expect("test-only parent required"));
    let vault: weka_core::Vault =
        serde_json::from_slice(&fs::read(root.join("vault/vault.json")).unwrap()).unwrap();
    let storage = VaultStorage {
        provider: provider(vault.drive.clone()),
    };
    let error = storage
        .acquire(&vault)
        .err()
        .expect("parent must hold OS lock");
    assert_eq!(error.code, "vault_busy");
    fs::write(root.join("child-lock-result"), error.code).unwrap();
}

#[test]
fn parser_handles_unusual_paths_and_conflicts() {
    let changes = weka_git::parse_status(b"? new file\0? line\nbreak\0").unwrap();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[1].path, Path::new("line\nbreak"));
    assert_eq!(
        weka_git::parse_status(b"u unresolved\0").unwrap_err().code,
        "git_conflict"
    );
    assert!(weka_git::parse_status(b"? ../escape\0").is_err());
    assert!(weka_git::parse_status(b"?\0").is_err());
}

#[test]
fn failed_catalogue_commit_preserves_partial_job_and_git_artifact() {
    let root = root();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    git(&source, &["init", "--initial-branch=main", "--template="]);
    fs::write(source.join("data"), b"synthetic retained data").unwrap();
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "fixture"]);
    let drive = drive(&root);
    let mut app = app(&root, provider(drive.clone()));
    let project = app
        .register("partial fixture".into(), source.clone())
        .unwrap();
    let vault = app.initialize_vault(&drive, "vault").unwrap();
    let injection = rusqlite::Connection::open(root.join("catalog.sqlite")).unwrap();
    injection.execute_batch("CREATE TRIGGER reject_fixture_version BEFORE INSERT ON versions BEGIN SELECT RAISE(ABORT,'fixture failure'); END;").unwrap();
    assert_eq!(
        app.sync(&project.id, &vault.id, true).unwrap_err().code,
        "database"
    );
    assert!(app.catalog.versions(&project.id).unwrap().is_empty());
    let jobs = app.catalog.jobs().unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].state, JobState::Partial);
    assert_eq!(jobs[0].version.state, JobState::Partial);
    assert!(
        vault
            .path
            .join("git")
            .join(format!("{}.git", project.id))
            .exists()
    );
    assert_eq!(
        fs::read(source.join("data")).unwrap(),
        b"synthetic retained data"
    );
    let reopened = weka_database::Database::open(&root.join("catalog.sqlite")).unwrap();
    assert_eq!(reopened.jobs().unwrap()[0].state, JobState::Partial);
}

#[test]
fn unknown_and_newer_catalogues_are_not_migrated_blindly() {
    let root = root();
    let legacy = root.join("legacy.sqlite");
    let connection = rusqlite::Connection::open(&legacy).unwrap();
    connection.execute_batch("CREATE TABLE legacy(value TEXT); INSERT INTO legacy VALUES('synthetic retained value');").unwrap();
    assert_eq!(
        weka_database::Database::open(&legacy).err().unwrap().code,
        "schema_unknown"
    );
    let value: String = connection
        .query_row("SELECT value FROM legacy", [], |r| r.get(0))
        .unwrap();
    assert_eq!(value, "synthetic retained value");
    let backups = fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("legacy.pre-migration-")
        })
        .count();
    assert_eq!(backups, 1);
    let newer = root.join("newer.sqlite");
    rusqlite::Connection::open(&newer)
        .unwrap()
        .execute_batch("PRAGMA user_version=99;")
        .unwrap();
    assert_eq!(
        weka_database::Database::open(&newer).err().unwrap().code,
        "schema_newer"
    );
}

struct SourceChangingGit(weka_git::Git);
#[test]
fn nested_lfs_attributes_and_gitlinks_are_not_silently_backed_up() {
    let root = root();
    let source = root.join("lfs-source");
    fs::create_dir(&source).unwrap();
    git(&source, &["init", "--initial-branch=main", "--template="]);
    fs::create_dir(source.join("nested")).unwrap();
    fs::write(
        source.join("nested/.gitattributes"),
        b"*.bin filter=lfs diff=lfs merge=lfs -text\n",
    )
    .unwrap();
    fs::write(
        source.join("nested/data.bin"),
        b"synthetic pointer-like data",
    )
    .unwrap();
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "nested LFS fixture"]);
    let engine = weka_git::Git::new("/usr/bin/git".into()).unwrap();
    assert_eq!(
        weka_core::GitEngine::inspect(&engine, &source)
            .unwrap_err()
            .code,
        "unsupported_lfs"
    );
    let gitlink = root.join("gitlink-source");
    fs::create_dir(&gitlink).unwrap();
    git(&gitlink, &["init", "--initial-branch=main", "--template="]);
    fs::write(gitlink.join("data"), b"synthetic").unwrap();
    git(&gitlink, &["add", "--all"]);
    git(&gitlink, &["commit", "-m", "fixture"]);
    let oid = Command::new("/usr/bin/git")
        .current_dir(&gitlink)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let oid = String::from_utf8(oid.stdout).unwrap();
    git(
        &gitlink,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{},module", oid.trim()),
        ],
    );
    assert_eq!(
        weka_core::GitEngine::inspect(&engine, &gitlink)
            .unwrap_err()
            .code,
        "unsupported_submodules"
    );
}
impl weka_core::GitEngine for SourceChangingGit {
    fn inspect(&self, source: &Path) -> Result<weka_core::Scan> {
        weka_core::GitEngine::inspect(&self.0, source)
    }
    fn backup(&self, source: &Path, bare: &Path, version: &weka_core::Version) -> Result<()> {
        weka_core::GitEngine::backup(&self.0, source, bare, version)?;
        fs::write(source.join("data"), b"changed during backup")?;
        Ok(())
    }
    fn verify(&self, bare: &Path, version: &weka_core::Version) -> Result<()> {
        weka_core::GitEngine::verify(&self.0, bare, version)
    }
    fn restore(&self, bare: &Path, version: &weka_core::Version, target: &Path) -> Result<()> {
        weka_core::GitEngine::restore(&self.0, bare, version, target)
    }
}
#[test]
fn source_change_during_backup_is_partial_not_verified() {
    let root = root();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    git(&source, &["init", "--initial-branch=main", "--template="]);
    fs::write(source.join("data"), b"initial fixture").unwrap();
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "fixture"]);
    let drive = drive(&root);
    let base = app(&root, provider(drive.clone()));
    let mut app = Service {
        catalog: base.catalog,
        git: SourceChangingGit(base.git),
        scanner: base.scanner,
        storage: base.storage,
    };
    let project = app
        .register("changing source".into(), source.clone())
        .unwrap();
    let vault = app.initialize_vault(&drive, "vault").unwrap();
    assert_eq!(
        app.sync(&project.id, &vault.id, true).unwrap_err().code,
        "source_changed"
    );
    assert!(app.catalog.versions(&project.id).unwrap().is_empty());
    assert_eq!(app.catalog.jobs().unwrap()[0].state, JobState::Partial);
    assert_eq!(
        fs::read(source.join("data")).unwrap(),
        b"changed during backup"
    );
    assert!(!vault.path.join("manifests").join(project.id).exists());
}

/// Vault metadata as written during an earlier plug, when the kernel had
/// assigned another device number to the very same volume.
fn vault_from_earlier_plug(storage: &VaultStorage<Drives>, drive: &Drive) -> weka_core::Vault {
    let mut vault = storage.initialize(drive, "vault").unwrap();
    vault.drive.device_id += 16;
    fs::write(
        vault.path.join("vault.json"),
        serde_json::to_vec_pretty(&vault).unwrap(),
    )
    .unwrap();
    vault
}

#[test]
fn replugged_volume_with_new_device_number_is_recognized_for_backup_and_restore() {
    let root = root();
    let volume = root.join("volume");
    fs::create_dir(&volume).unwrap();
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    git(&source, &["init", "--initial-branch=main", "--template="]);
    fs::write(source.join("data.txt"), b"kept across replug").unwrap();
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "baseline"]);
    let drive = drive(&volume);
    let mut app = app(&root, provider(drive.clone()));
    let vault = vault_from_earlier_plug(&app.storage, &drive);
    app.catalog.add_vault(&vault).unwrap();
    let header = fs::read(vault.path.join("vault.json")).unwrap();
    let project = app.register("replug fixture".into(), source).unwrap();
    let job = app.sync(&project.id, &vault.id, true).unwrap();
    assert_eq!(job.state, JobState::Verified);
    let target = root.join("restored");
    app.restore(&job.version.id, &target, true).unwrap();
    assert_eq!(
        fs::read(target.join("data.txt")).unwrap(),
        b"kept across replug"
    );
    // Recognition never rewrites the durable vault identity.
    assert_eq!(fs::read(vault.path.join("vault.json")).unwrap(), header);
}

#[test]
fn replug_tolerance_keeps_every_other_identity_check() {
    let root = root();
    let drive = drive(&root);
    let provider = provider(drive.clone());
    let storage = VaultStorage {
        provider: provider.clone(),
    };
    let vault = vault_from_earlier_plug(&storage, &drive);
    let refused = |change: fn(&mut Drive)| {
        let mut other = drive.clone();
        change(&mut other);
        provider.current.lock().unwrap()[0] = other;
        let code = storage.acquire(&vault).err().unwrap().code;
        provider.current.lock().unwrap()[0] = drive.clone();
        code
    };
    assert_eq!(
        refused(|d| d.volume_id = "replacement".into()),
        "drive_changed"
    );
    assert_eq!(refused(|d| d.filesystem = "exfat".into()), "drive_changed");
    assert_eq!(refused(|d| d.read_only = true), "drive_changed");
    assert_eq!(refused(|d| d.external = false), "drive_changed");
    assert_eq!(refused(|d| d.mount_root.push("moved")), "drive_absent");
    // The announced number must still be the one really mounted there.
    assert_eq!(refused(|d| d.device_id += 1), "drive_changed");
    // Once an operation holds the vault, a new number means a replug: stop.
    let guard = storage.acquire(&vault).unwrap();
    provider.current.lock().unwrap()[0].device_id += 1;
    assert_eq!(guard.check().unwrap_err().code, "drive_changed");
}
