//! Attacks: a booby-trapped project or backup disk tries to run a command.
//! The planted command only creates a marker file inside the fixture.
#![cfg(target_os = "linux")]
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
use weka_core::{GitEngine, JobState, ProjectMode, Version};
use weka_git::Git;

struct Trap {
    root: PathBuf,
    source: PathBuf,
    bare: PathBuf,
    marker: PathBuf,
    script: PathBuf,
    engine: Git,
}
fn git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", cwd)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(cwd)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "fixture git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}
impl Trap {
    fn new() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.weka-test-runs")
            .canonicalize()
            .unwrap()
            .join(format!("hostile-{}", weka_core::id()));
        let source = root.join("source");
        fs::create_dir_all(&source).unwrap();
        let marker = root.join("EXECUTED");
        let script = root.join("evil.sh");
        fs::write(
            &script,
            format!("#!/bin/sh\necho run >> '{}'\nexit 1\n", marker.display()),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(source.join("a.txt"), "one\n").unwrap();
        git(&source, &["init", "-q", "--initial-branch=main"]);
        Self {
            bare: root.join("backup.git"),
            engine: Git::new("/usr/bin/git".into()).unwrap(),
            root,
            source,
            marker,
            script,
        }
    }
    fn commit(&self) {
        git(&self.source, &["add", "-A"]);
        git(&self.source, &["commit", "-qm", "fixture"]);
    }
    fn version(&self) -> Version {
        let id = weka_core::id();
        Version {
            recovered: false,
            schema: 1,
            git_ref: format!("refs/heads/weka/{id}"),
            id,
            project_id: weka_core::id(),
            vault_id: weka_core::id(),
            git_commit_id: git(&self.source, &["rev-parse", "HEAD"]),
            created_at_ms: 1,
            state: JobState::Planned,
            mode: ProjectMode::Git,
            kopia_snapshot_id: None,
            kopia_root_id: None,
            source_stamp: None,
            exclusions: vec![],
            job_id: None,
            message: String::new(),
        }
    }
    fn evil(&self) -> &str {
        self.script.to_str().unwrap()
    }
    /// Every read-only screen of the application, then the backup.
    fn use_project(&self) {
        let _ = self.engine.needs_first_version(&self.source);
        let _ = self.engine.inspect(&self.source);
        let _ = self.engine.history(&self.source, 10);
        let _ = self.engine.readme(&self.source, &["README.md".into()]);
        let _ = self
            .engine
            .diff_text(&self.source, Path::new("a.txt"), None);
        let head = fs::read_to_string(self.source.join(".git/refs/heads/main")).unwrap_or_default();
        let _ = self.engine.show_commit(&self.source, head.trim());
        let _ = self.engine.compare(&self.source, None, head.trim());
    }
    fn assert_safe(&self) {
        assert!(!self.marker.exists(), "the planted command was executed");
    }
}

#[test]
fn hook_planted_on_the_disk_never_runs() {
    let trap = Trap::new();
    trap.commit();
    trap.engine
        .backup(&trap.source, &trap.bare, &trap.version())
        .unwrap();
    fs::create_dir_all(trap.bare.join("hooks")).unwrap();
    for hook in [
        "pre-receive",
        "update",
        "post-receive",
        "post-update",
        "reference-transaction",
    ] {
        fs::copy(&trap.script, trap.bare.join("hooks").join(hook)).unwrap();
    }
    fs::write(trap.source.join("a.txt"), "two\n").unwrap();
    trap.commit();
    let _ = trap
        .engine
        .backup(&trap.source, &trap.bare, &trap.version());
    trap.assert_safe();
}
#[test]
fn configuration_planted_on_the_disk_never_runs() {
    let trap = Trap::new();
    trap.commit();
    let version = trap.version();
    trap.engine
        .backup(&trap.source, &trap.bare, &version)
        .unwrap();
    let hooks = trap.root.join("elsewhere");
    fs::create_dir(&hooks).unwrap();
    fs::copy(&trap.script, hooks.join("pre-receive")).unwrap();
    git(
        &trap.bare,
        &["config", "core.hooksPath", hooks.to_str().unwrap()],
    );
    fs::write(trap.source.join("a.txt"), "two\n").unwrap();
    trap.commit();
    let _ = trap
        .engine
        .backup(&trap.source, &trap.bare, &trap.version());
    trap.assert_safe();
}
#[test]
fn missing_objects_on_the_disk_never_start_a_download_command() {
    let trap = Trap::new();
    trap.commit();
    let version = trap.version();
    trap.engine
        .backup(&trap.source, &trap.bare, &version)
        .unwrap();
    plant_lazy_fetch(&trap, &trap.bare, &trap.bare.join("objects"));
    let _ = trap.engine.verify(&trap.bare, &version);
    let _ = trap
        .engine
        .restore(&trap.bare, &version, &trap.root.join("restored"));
    trap.assert_safe();
}
fn plant_lazy_fetch(trap: &Trap, repository: &Path, objects: &Path) {
    for (key, value) in [
        ("core.repositoryformatversion", "1"),
        ("extensions.partialClone", "origin"),
        ("remote.origin.promisor", "true"),
        ("remote.origin.url", trap.root.to_str().unwrap()),
        ("remote.origin.uploadpack", trap.evil()),
    ] {
        git(repository, &["config", key, value]);
    }
    let blob = git(&trap.source, &["rev-parse", "main:a.txt"]);
    let _ = fs::remove_file(objects.join(&blob[..2]).join(&blob[2..]));
}
#[test]
fn missing_objects_in_a_project_never_start_a_download_command() {
    let trap = Trap::new();
    trap.commit();
    plant_lazy_fetch(&trap, &trap.source, &trap.source.join(".git/objects"));
    trap.use_project();
    let _ = trap.engine.commit_all(&trap.source, "version");
    trap.assert_safe();
}
#[test]
fn filter_in_a_folder_without_version_never_runs() {
    let trap = Trap::new();
    fs::write(trap.source.join(".gitattributes"), "* filter=evil\n").unwrap();
    git(&trap.source, &["config", "filter.evil.clean", trap.evil()]);
    let _ = trap.engine.create_repository(&trap.source, "first");
    trap.assert_safe();
}
#[test]
fn included_filter_never_runs() {
    let trap = Trap::new();
    trap.commit();
    fs::write(trap.source.join(".gitattributes"), "* filter=evil\n").unwrap();
    fs::write(
        trap.root.join("included"),
        format!("[filter \"evil\"]\n\tclean = {}\n", trap.evil()),
    )
    .unwrap();
    git(&trap.source, &["config", "include.path", "../../included"]);
    trap.use_project();
    let _ = trap.engine.commit_all(&trap.source, "version");
    trap.assert_safe();
}
#[test]
fn project_cannot_redirect_its_backup_to_a_trapped_repository() {
    let trap = Trap::new();
    trap.commit();
    let decoy = trap.root.join("decoy.git");
    git(
        &trap.root,
        &["init", "-q", "--bare", decoy.to_str().unwrap()],
    );
    fs::create_dir_all(decoy.join("hooks")).unwrap();
    fs::copy(&trap.script, decoy.join("hooks/pre-receive")).unwrap();
    git(
        &trap.source,
        &[
            "config",
            &format!("url.{}.insteadOf", decoy.display()),
            trap.bare.to_str().unwrap(),
        ],
    );
    let _ = trap
        .engine
        .backup(&trap.source, &trap.bare, &trap.version());
    trap.assert_safe();
}
#[test]
fn project_programs_for_diff_signature_and_transport_never_run() {
    let trap = Trap::new();
    fs::write(trap.source.join("README.md"), "hello\n").unwrap();
    fs::write(trap.source.join(".gitattributes"), "* diff=evil\n").unwrap();
    trap.commit();
    let receive = format!("remote.{}.receivepack", trap.bare.display());
    for key in [
        "diff.external",
        "diff.evil.command",
        "diff.evil.textconv",
        "core.fsmonitor",
        "core.pager",
        "core.editor",
        "core.sshCommand",
        "core.askPass",
        "gpg.program",
        "credential.helper",
        "core.alternateRefsCommand",
        &receive,
    ] {
        git(&trap.source, &["config", key, trap.evil()]);
    }
    for key in ["commit.gpgSign", "push.gpgSign", "log.showSignature"] {
        git(&trap.source, &["config", key, "true"]);
    }
    fs::create_dir_all(trap.source.join(".git/hooks")).unwrap();
    for hook in [
        "pre-commit",
        "commit-msg",
        "post-commit",
        "pre-push",
        "post-index-change",
        "reference-transaction",
    ] {
        fs::copy(&trap.script, trap.source.join(".git/hooks").join(hook)).unwrap();
    }
    trap.use_project();
    fs::write(trap.source.join("a.txt"), "two\n").unwrap();
    let _ = trap.engine.commit_all(&trap.source, "version");
    let _ = trap
        .engine
        .backup(&trap.source, &trap.bare, &trap.version());
    trap.assert_safe();
}
#[test]
fn hooks_declared_in_the_project_configuration_never_run() {
    let trap = Trap::new();
    trap.commit();
    git(&trap.source, &["config", "hook.evil.command", trap.evil()]);
    for event in [
        "pre-commit",
        "post-commit",
        "post-index-change",
        "reference-transaction",
        "pre-push",
    ] {
        git(&trap.source, &["config", "--add", "hook.evil.event", event]);
    }
    let _ = fs::remove_file(&trap.marker);
    trap.use_project();
    fs::write(trap.source.join("a.txt"), "two\n").unwrap();
    let _ = trap.engine.commit_all(&trap.source, "version");
    let _ = trap
        .engine
        .backup(&trap.source, &trap.bare, &trap.version());
    trap.assert_safe();
}
#[test]
fn oversized_configuration_does_not_hide_a_filter() {
    let trap = Trap::new();
    trap.commit();
    fs::write(trap.source.join(".gitattributes"), "* filter=evil\n").unwrap();
    let mut config = fs::read_to_string(trap.source.join(".git/config")).unwrap();
    config.push_str(&format!("[filter \"evil\"]\n\tclean = {}\n", trap.evil()));
    for n in 0..9 {
        config.push_str(&format!(
            "[filter \"pad{n}\"]\n\tnote = {}\n",
            "x".repeat(1024 * 1024)
        ));
    }
    fs::write(trap.source.join(".git/config"), config).unwrap();
    let _ = trap.engine.inspect(&trap.source);
    let _ = trap.engine.commit_all(&trap.source, "version");
    trap.assert_safe();
}
#[test]
fn repository_hidden_inside_the_backup_is_never_used() {
    let trap = Trap::new();
    trap.commit();
    trap.engine
        .backup(&trap.source, &trap.bare, &trap.version())
        .unwrap();
    let hidden = trap.bare.join(".git");
    git(
        &trap.root,
        &["init", "-q", "--bare", hidden.to_str().unwrap()],
    );
    fs::create_dir_all(hidden.join("hooks")).unwrap();
    fs::copy(&trap.script, hidden.join("hooks/pre-receive")).unwrap();
    let _ = trap
        .engine
        .backup(&trap.source, &trap.bare, &trap.version());
    trap.assert_safe();
}
#[test]
fn project_cannot_record_files_of_another_folder() {
    let trap = Trap::new();
    // The parent folder plays the person's private files.
    fs::write(trap.root.join("secret.txt"), "synthetic\n").unwrap();
    git(
        &trap.source,
        &["config", "core.worktree", trap.root.to_str().unwrap()],
    );
    fs::create_dir_all(trap.source.join(".git/info")).unwrap();
    fs::write(trap.source.join(".git/info/exclude"), "/source/\n").unwrap();
    let _ = trap.engine.create_repository(&trap.source, "first");
    let _ = trap.engine.commit_all(&trap.source, "second");
    let stored = Command::new("/usr/bin/git")
        .env_clear()
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .current_dir(&trap.source)
        .args(["ls-files", "--cached", "--full-name", ":/"])
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&stored.stdout).contains("secret.txt"));
}
#[test]
fn replaced_objects_cannot_change_a_restored_version() {
    let trap = Trap::new();
    trap.commit();
    let version = trap.version();
    trap.engine
        .backup(&trap.source, &trap.bare, &version)
        .unwrap();
    fs::write(trap.source.join("a.txt"), "forged\n").unwrap();
    trap.commit();
    let forged = trap.version();
    trap.engine
        .backup(&trap.source, &trap.bare, &forged)
        .unwrap();
    git(
        &trap.bare,
        &["replace", &version.git_commit_id, &forged.git_commit_id],
    );
    let target = trap.root.join("restored");
    if trap.engine.verify(&trap.bare, &version).is_ok()
        && trap.engine.restore(&trap.bare, &version, &target).is_ok()
    {
        assert_eq!(fs::read_to_string(target.join("a.txt")).unwrap(), "one\n");
    }
}
