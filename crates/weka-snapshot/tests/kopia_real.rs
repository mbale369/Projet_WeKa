//! Explicitly selected real Kopia tests. Missing tool is failure, never silent PASS.
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use weka_core::{
    Catalog, Drive, DriveProvider, GitEngine, JobState, Project, ProjectMode, Result, Secret,
    SecretStore, SnapshotArtifact, SnapshotEngine, SnapshotStats, SourceStamp, Vault, VaultSession,
    Version,
};
use weka_security::secrets::MemorySecrets;
use weka_snapshot::Kopia;
struct Drives(Drive);
impl DriveProvider for Drives {
    fn drives(&self) -> Result<Vec<Drive>> {
        Ok(vec![self.0.clone()])
    }
    fn available_space(&self, _: &Path) -> Result<u64> {
        Ok(512 * 1024 * 1024)
    }
}
type App = weka_core::Service<
    weka_database::Database,
    weka_git::Git,
    weka_scanner::MetadataScanner,
    weka_storage::VaultStorage<Drives>,
>;
fn setup() -> (App, Kopia, PathBuf, Vault, Arc<MemorySecrets>) {
    use std::os::unix::fs::MetadataExt;
    let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.weka-test-runs")
        .canonicalize()
        .unwrap();
    let root = parent.join(format!("smart-{}", weka_core::id()));
    fs::create_dir(&root).unwrap();
    let mount = root.join("volume");
    fs::create_dir(&mount).unwrap();
    let data = root.join("data");
    fs::create_dir(&data).unwrap();
    let drive = Drive {
        volume_id: "smart-synthetic-volume".into(),
        mount_root: mount.clone(),
        device_id: mount.metadata().unwrap().dev(),
        filesystem: "ext4".into(),
        read_only: false,
        external: true,
    };
    let mut app = weka_core::Service {
        catalog: weka_database::Database::open(&data.join("catalog.sqlite")).unwrap(),
        git: weka_git::Git::new("/usr/bin/git".into()).unwrap(),
        scanner: weka_scanner::MetadataScanner,
        storage: weka_storage::VaultStorage {
            provider: Drives(drive.clone()),
        },
    };
    let vault = app.initialize_vault(&drive, "vault").unwrap();
    let secrets = Arc::new(MemorySecrets::default());
    let engine = Kopia::installed(root.join("state"), secrets.clone()).unwrap();
    let secret = Secret::new(format!("{}-{}", weka_core::id(), weka_core::id())).unwrap();
    app.initialize_snapshots(&vault.id, &engine, &secret, true, true)
        .unwrap();
    (app, engine, root, vault, secrets)
}
fn source(root: &Path) -> PathBuf {
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    fs::write(
        source.join("binary.bin"),
        (0u8..=255).cycle().take(1024 * 1024).collect::<Vec<_>>(),
    )
    .unwrap();
    fs::write(source.join("texte été.txt"), b"version one\n").unwrap();
    fs::write(source.join("empty"), []).unwrap();
    fs::write(source.join("line\nbreak.txt"), b"unusual name").unwrap();
    fs::create_dir(source.join("empty-dir")).unwrap();
    fs::create_dir(source.join("cache")).unwrap();
    fs::write(
        source.join("cache/excluded.tmp"),
        b"synthetic excluded data",
    )
    .unwrap();
    source
}
fn git(source: &Path, args: &[&str]) {
    let out = Command::new("/usr/bin/git")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", source)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(source)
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
    assert!(out.status.success(), "Fixture Git failed");
}
#[test]
fn snapshot_two_versions_binary_restore_and_literal_exclusions() {
    let (mut app, engine, root, vault, _) = setup();
    let source = source(&root);
    let p = app
        .register_mode(
            "Snapshot fixture".into(),
            source.clone(),
            ProjectMode::Snapshot,
            vec!["cache".into()],
            &engine,
            true,
        )
        .unwrap();
    let one = app
        .sync_with_snapshots(&p.id, &vault.id, &engine, true)
        .unwrap();
    assert_eq!(one.state, JobState::Verified);
    let old_binary = fs::read(source.join("binary.bin")).unwrap();
    fs::write(source.join("binary.bin"), vec![42; 1024 * 1024]).unwrap();
    fs::write(source.join("texte été.txt"), b"version two\n").unwrap();
    let scan = app.scan_with_snapshots(&p.id, &engine).unwrap();
    assert!(
        scan.changes
            .iter()
            .any(|c| c.path == Path::new("binary.bin"))
    );
    let two = app
        .sync_with_snapshots(&p.id, &vault.id, &engine, true)
        .unwrap();
    assert_ne!(one.version.kopia_snapshot_id, two.version.kopia_snapshot_id);
    let target = root.join("restore-one");
    app.restore_with_snapshots(&one.version.id, &target, &engine, true)
        .unwrap();
    assert_eq!(fs::read(target.join("binary.bin")).unwrap(), old_binary);
    assert_eq!(
        fs::read(target.join("texte été.txt")).unwrap(),
        b"version one\n"
    );
    assert!(target.join("empty-dir").is_dir());
    assert!(!target.join("cache").exists());
    assert_eq!(
        fs::read(source.join("texte été.txt")).unwrap(),
        b"version two\n"
    );
    assert_eq!(app.catalog.versions(&p.id).unwrap().len(), 2);
    println!(
        "PASS real Kopia Snapshot: 2 versions, binary bytes exact, empty directory, Unicode/newline names and literal exclusion; fixture {}",
        root.file_name().unwrap().to_string_lossy()
    );
}
/// 200 MiB, twice the largest file GitHub accepts. Run explicitly: writes ~600 MiB, then removes it.
#[test]
#[ignore = "large; run with --ignored"]
fn large_file_second_version_stores_only_what_changed() {
    fn stored(path: &Path) -> u64 {
        fs::read_dir(path)
            .unwrap()
            .map(|entry| entry.unwrap())
            .map(|entry| match entry.metadata().unwrap() {
                m if m.is_dir() => stored(&entry.path()),
                m => m.len(),
            })
            .sum()
    }
    const MIB: usize = 1024 * 1024;
    let (mut app, engine, root, vault, _) = setup();
    let source = root.join("large");
    fs::create_dir(&source).unwrap();
    // Pseudo-random bytes: compression cannot flatter the result.
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut original = Vec::with_capacity(200 * MIB);
    while original.len() < 200 * MIB {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        original.extend_from_slice(&state.to_le_bytes());
    }
    fs::write(source.join("plan.bin"), &original).unwrap();
    let project = app
        .register_mode(
            "Large fixture".into(),
            source.clone(),
            ProjectMode::Snapshot,
            vec![],
            &engine,
            true,
        )
        .unwrap();
    let one = app
        .sync_with_snapshots(&project.id, &vault.id, &engine, true)
        .unwrap();
    let first = stored(&vault.path);
    let mut edited = original.clone();
    edited[100 * MIB..101 * MIB].fill(7);
    fs::write(source.join("plan.bin"), &edited).unwrap();
    let two = app
        .sync_with_snapshots(&project.id, &vault.id, &engine, true)
        .unwrap();
    let added = stored(&vault.path) - first;
    assert_eq!(
        (one.state, two.state),
        (JobState::Verified, JobState::Verified)
    );
    assert!(
        added < 20 * MIB as u64,
        "second version added {added} bytes"
    );
    let target = root.join("restored");
    app.restore_with_snapshots(&one.version.id, &target, &engine, true)
        .unwrap();
    assert!(fs::read(target.join("plan.bin")).unwrap() == original);
    println!(
        "PASS large file: first {} MiB, second +{} KiB",
        first / MIB as u64,
        added / 1024
    );
    fs::remove_dir_all(&root).unwrap();
}
struct Interrupted {
    inner: Kopia,
    once: AtomicBool,
}

#[test]
fn wrong_secret_keeps_previous_version_restorable_and_failed_job_partial() {
    let (mut app, engine, root, vault, _) = setup();
    let source = source(&root);
    let project = app
        .register_mode(
            "Secret failure fixture".into(),
            source.clone(),
            ProjectMode::Snapshot,
            vec!["cache".into()],
            &engine,
            true,
        )
        .unwrap();
    let saved = app
        .sync_with_snapshots(&project.id, &vault.id, &engine, true)
        .unwrap();
    let wrong_secrets = Arc::new(MemorySecrets::default());
    let wrong = Secret::new(format!("{}-{}", weka_core::id(), weka_core::id())).unwrap();
    wrong_secrets.put(&vault.id, &wrong).unwrap();
    let wrong_engine = Kopia::installed(root.join("wrong-secret-state"), wrong_secrets).unwrap();
    fs::write(source.join("texte été.txt"), b"new state not backed up\n").unwrap();
    assert!(
        app.sync_with_snapshots(&project.id, &vault.id, &wrong_engine, true)
            .is_err()
    );
    assert_eq!(app.catalog.versions(&project.id).unwrap().len(), 1);
    assert!(
        app.catalog
            .jobs()
            .unwrap()
            .iter()
            .any(|job| job.state == JobState::Partial && job.error_code.is_some())
    );
    let target = root.join("restore-after-wrong-secret");
    app.restore_with_snapshots(&saved.version.id, &target, &engine, true)
        .unwrap();
    assert_eq!(
        fs::read(target.join("texte été.txt")).unwrap(),
        b"version one\n"
    );
    assert_eq!(
        fs::read(source.join("texte été.txt")).unwrap(),
        b"new state not backed up\n"
    );
}

#[test]
fn changed_source_refuses_resume_and_retains_partial_job_and_artifact() {
    let (mut app, engine, root, vault, _) = setup();
    let source = source(&root);
    let project = app
        .register_mode(
            "Changed source fixture".into(),
            source.clone(),
            ProjectMode::Snapshot,
            vec!["cache".into()],
            &engine,
            true,
        )
        .unwrap();
    let engine = Interrupted {
        inner: engine,
        once: AtomicBool::new(true),
    };
    assert_eq!(
        app.sync_with_snapshots(&project.id, &vault.id, &engine, true)
            .unwrap_err()
            .code,
        "simulated_interruption"
    );
    let job = app.catalog.jobs().unwrap()[0].clone();
    fs::write(source.join("texte été.txt"), b"changed before resume\n").unwrap();
    assert_eq!(
        app.resume_snapshot_job(&job.id, &engine, true)
            .unwrap_err()
            .code,
        "source_changed"
    );
    assert_eq!(app.catalog.job(&job.id).unwrap().state, JobState::Partial);
    assert!(app.catalog.versions(&project.id).unwrap().is_empty());
    use weka_core::Storage;
    let guard = app.storage.acquire(&vault).unwrap();
    let artifact = engine
        .find(&vault, guard.as_ref(), &job.id)
        .unwrap()
        .expect("Unacknowledged snapshot must remain available");
    engine.verify(&vault, guard.as_ref(), &artifact).unwrap();
    assert_eq!(
        fs::read(source.join("texte été.txt")).unwrap(),
        b"changed before resume\n"
    );
}

impl SnapshotEngine for Interrupted {
    fn inspect_source(&self, p: &Project, h: bool) -> Result<SourceStamp> {
        self.inner.inspect_source(p, h)
    }
    fn initialize(&self, v: &Vault, s: &dyn VaultSession, k: &Secret) -> Result<()> {
        self.inner.initialize(v, s, k)
    }
    fn probe(&self, v: &Vault, s: &dyn VaultSession) -> Result<()> {
        self.inner.probe(v, s)
    }
    fn create(
        &self,
        p: &Project,
        v: &Vault,
        s: &dyn VaultSession,
        version: &Version,
    ) -> Result<SnapshotArtifact> {
        let a = self.inner.create(p, v, s, version)?;
        if self.once.swap(false, Ordering::SeqCst) {
            return Err(weka_core::Error::new(
                "simulated_interruption",
                "Snapshot completed but acknowledgement deliberately interrupted",
            ));
        }
        Ok(a)
    }
    fn find(&self, v: &Vault, s: &dyn VaultSession, id: &str) -> Result<Option<SnapshotArtifact>> {
        self.inner.find(v, s, id)
    }
    fn verify(&self, v: &Vault, s: &dyn VaultSession, a: &SnapshotArtifact) -> Result<()> {
        self.inner.verify(v, s, a)
    }
    fn restore_to(
        &self,
        v: &Vault,
        s: &dyn VaultSession,
        a: &SnapshotArtifact,
        t: &Path,
    ) -> Result<()> {
        self.inner.restore_to(v, s, a, t)
    }
    fn stats(&self, v: &Vault, s: &dyn VaultSession) -> Result<SnapshotStats> {
        self.inner.stats(v, s)
    }
}
#[test]
fn hybrid_interrupted_ack_resumes_same_snapshot_and_restores_git_context() {
    let (mut app, engine, root, vault, _) = setup();
    let source = source(&root);
    git(&source, &["init", "--initial-branch=main", "--template="]);
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "synthetic committed baseline"]);
    fs::write(
        source.join("texte été.txt"),
        b"uncommitted state captured by snapshot\n",
    )
    .unwrap();
    let p = app
        .register_mode(
            "Hybrid fixture".into(),
            source.clone(),
            ProjectMode::Hybrid,
            vec!["cache".into()],
            &engine,
            true,
        )
        .unwrap();
    let engine = Interrupted {
        inner: engine,
        once: AtomicBool::new(true),
    };
    assert_eq!(
        app.sync_with_snapshots(&p.id, &vault.id, &engine, true)
            .unwrap_err()
            .code,
        "simulated_interruption"
    );
    assert!(app.catalog.versions(&p.id).unwrap().is_empty());
    let job = app.catalog.jobs().unwrap()[0].clone();
    assert_eq!(job.state, JobState::Partial);
    assert!(job.version.kopia_snapshot_id.is_none());
    let resumed = app.resume_snapshot_job(&job.id, &engine, true).unwrap();
    assert_eq!(resumed.id, job.id);
    assert_eq!(resumed.state, JobState::Verified);
    assert_eq!(app.catalog.versions(&p.id).unwrap().len(), 1);
    let target = root.join("hybrid-restored");
    app.restore_with_snapshots(&resumed.version.id, &target, &engine, true)
        .unwrap();
    assert_eq!(
        fs::read(target.join("texte été.txt")).unwrap(),
        b"uncommitted state captured by snapshot\n"
    );
    assert!(target.join(".git").is_dir());
    let status = app.git.inspect(&target).unwrap();
    assert_eq!(status.head, resumed.version.git_commit_id);
    assert!(!status.changes.is_empty());
    assert_eq!(
        fs::read(source.join("texte été.txt")).unwrap(),
        b"uncommitted state captured by snapshot\n"
    );
    println!(
        "PASS real Kopia Hybrid: interrupted acknowledgement stays partial, tag reconciliation, same job resumed, restored files and Git context; fixture {}",
        root.file_name().unwrap().to_string_lossy()
    );
}
