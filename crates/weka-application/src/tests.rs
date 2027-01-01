use super::*;
use std::process::Command;
struct FakeDrive {
    root: PathBuf,
}
impl DriveProvider for FakeDrive {
    fn drives(&self) -> Result<Vec<Drive>> {
        use std::os::unix::fs::MetadataExt;
        Ok(vec![Drive {
            volume_id: "synthetic-volume".into(),
            mount_root: self.root.clone(),
            device_id: self.root.metadata()?.dev(),
            filesystem: "ext4".into(),
            external: true,
            read_only: false,
        }])
    }
    fn available_space(&self, _: &Path) -> Result<u64> {
        Ok(512 * 1024 * 1024)
    }
}
fn setup() -> (DesktopSession, PathBuf, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.weka-test-runs")
        .canonicalize()
        .unwrap()
        .join(format!("desktop-{}", weka_core::id()));
    std::fs::create_dir(&root).unwrap();
    let mount = root.join("mount");
    std::fs::create_dir(&mount).unwrap();
    let source = root.join("source");
    std::fs::create_dir(&source).unwrap();
    git(&source, &["init", "--initial-branch=main", "--template="]);
    std::fs::write(source.join("data.txt"), b"version one\n").unwrap();
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "fixture one"]);
    let session = DesktopSession::new(
        root.join("data"),
        Provider(Arc::new(FakeDrive {
            root: mount.clone(),
        })),
    )
    .unwrap();
    (session, root, source)
}
fn git(root: &Path, args: &[&str]) {
    let output = Command::new("/usr/bin/git")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(root)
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
    assert!(output.status.success(), "Fixture Git failure");
}
fn apply(session: &DesktopSession, action: Action) -> Value {
    let plan = session.call(Request::Plan { action }).unwrap();
    session
        .call(Request::Apply {
            plan_id: plan["id"].as_str().unwrap().into(),
        })
        .unwrap()
}

/// Explicit real-Kopia recipe; ordinary workspace tests do not require the tool.
#[cfg(feature = "fixture-harness")]
#[test]
fn hybrid_verify_requires_both_git_and_kopia_through_desktop_plans() {
    use weka_core::SecretStore;
    use weka_security::secrets::MemorySecrets;
    let (session, root, source) = setup();
    let secrets = Arc::new(MemorySecrets::default());
    let engine = weka_snapshot::Kopia::installed(root.join("snapshot-state"), secrets).unwrap();
    let session = session.with_snapshot_engine(Arc::new(engine));
    let vault = apply(
        &session,
        Action::Initialize {
            mount: root.join("mount"),
            name: "vault".into(),
        },
    );
    let vault_id = vault["id"].as_str().unwrap().to_owned();
    let plan = session
        .call(Request::Plan {
            action: Action::SetupSnapshots {
                vault_id: vault_id.clone(),
            },
        })
        .unwrap();
    session
        .call(Request::ApplySecret {
            plan_id: plan["id"].as_str().unwrap().into(),
            password: Secret::new(format!("{}-{}", weka_core::id(), weka_core::id())).unwrap(),
            recovery_ack: true,
        })
        .unwrap();
    let project = apply(
        &session,
        Action::Register {
            name: "Hybrid verification fixture".into(),
            path: source.clone(),
            mode: ProjectMode::Hybrid,
            exclusions: vec![],
        },
    );
    let project_id = project["id"].as_str().unwrap().to_owned();
    let sync = apply(
        &session,
        Action::Sync {
            projects: vec![project_id.clone()],
            vault_id: vault_id.clone(),
            message: "Synthetic proof".into(),
        },
    );
    let version_id = sync["results"][0]["job"]["version"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        apply(
            &session,
            Action::Verify {
                version_id: version_id.clone()
            }
        )["integrity_verified"],
        true
    );

    let wrong_secrets = Arc::new(MemorySecrets::default());
    wrong_secrets
        .put(
            &vault_id,
            &Secret::new(format!("{}-{}", weka_core::id(), weka_core::id())).unwrap(),
        )
        .unwrap();
    let wrong_engine =
        weka_snapshot::Kopia::installed(root.join("wrong-secret-state"), wrong_secrets).unwrap();
    let wrong_session = DesktopSession::new(session.data_dir.clone(), session.provider.clone())
        .unwrap()
        .with_snapshot_engine(Arc::new(wrong_engine));
    let plan = wrong_session
        .call(Request::Plan {
            action: Action::Verify {
                version_id: version_id.clone(),
            },
        })
        .unwrap();
    assert!(
        wrong_session
            .call(Request::Apply {
                plan_id: plan["id"].as_str().unwrap().into()
            })
            .is_err()
    );

    // Refuse executable Git configuration without executing it or altering objects.
    let bare = root
        .join("mount/vault/git")
        .join(format!("{project_id}.git"));
    // Deliberately point the synthetic immutable version ref at a different commit.
    // No user repository or existing backup is involved.
    git(
        &source,
        &[
            "commit",
            "--allow-empty",
            "-m",
            "different synthetic commit",
        ],
    );
    let replacement = session.app().unwrap().git.inspect(&source).unwrap().head;
    git(&bare, &["fetch", source.to_str().unwrap(), "HEAD"]);
    let version_ref = format!("refs/heads/weka/{version_id}");
    git(&bare, &["update-ref", &version_ref, &replacement]);
    let plan = session
        .call(Request::Plan {
            action: Action::Verify {
                version_id: version_id.clone(),
            },
        })
        .unwrap();
    assert_eq!(
        session
            .call(Request::Apply {
                plan_id: plan["id"].as_str().unwrap().into()
            })
            .unwrap_err()
            .code,
        "integrity"
    );
    git(&bare, &["config", "filter.fixture.clean", "false"]);
    let plan = session
        .call(Request::Plan {
            action: Action::Verify { version_id },
        })
        .unwrap();
    assert_eq!(
        session
            .call(Request::Apply {
                plan_id: plan["id"].as_str().unwrap().into()
            })
            .unwrap_err()
            .code,
        "unsafe_git_config"
    );
    assert_eq!(
        std::fs::read(source.join("data.txt")).unwrap(),
        b"version one\n"
    );
}
#[test]
fn actual_service_roundtrip_plans_archive_preferences_and_diff() {
    let (session, root, source) = setup();
    let project = session
        .call(Request::AddProject {
            name: "Synthetic desktop".into(),
            path: source.clone(),
        })
        .unwrap();
    let pid = project["id"].as_str().unwrap().to_owned();
    let vault = apply(
        &session,
        Action::Initialize {
            mount: root.join("mount"),
            name: "vault".into(),
        },
    );
    let vid = vault["id"].as_str().unwrap().to_owned();
    let plan = session
        .call(Request::Plan {
            action: Action::Sync {
                projects: vec![pid.clone()],
                vault_id: vid.clone(),
                message: String::new(),
            },
        })
        .unwrap();
    let token = plan["id"].as_str().unwrap().to_owned();
    let result = session
        .call(Request::Apply {
            plan_id: token.clone(),
        })
        .unwrap();
    assert_eq!(result["results"][0]["job"]["state"], "verified");
    assert_eq!(
        session
            .call(Request::Apply { plan_id: token })
            .unwrap_err()
            .code,
        "plan_missing"
    );
    std::fs::write(source.join("data.txt"), b"version two\n").unwrap();
    git(&source, &["add", "--all"]);
    git(&source, &["commit", "-m", "fixture two"]);
    let details = session
        .call(Request::Details {
            project_id: pid.clone(),
        })
        .unwrap();
    assert_eq!(details["pending"].as_array().unwrap().len(), 1);
    let diff = session
        .call(Request::Diff {
            project_id: pid.clone(),
            path: "data.txt".into(),
        })
        .unwrap();
    assert!(diff["text"].as_str().unwrap().contains("+version two"));
    let version = details["versions"][0]["id"].as_str().unwrap();
    let target = root.join("restored");
    apply(
        &session,
        Action::Restore {
            version_id: version.into(),
            target: target.clone(),
        },
    );
    assert_eq!(
        std::fs::read(target.join("data.txt")).unwrap(),
        b"version one\n"
    );
    session
        .call(Request::Preferences {
            preferences: Preferences {
                language: "en".into(),
                theme: "light".into(),
                compact: true,
            },
        })
        .unwrap();
    assert_eq!(
        session.call(Request::Snapshot).unwrap()["preferences"]["language"],
        "en"
    );
    apply(
        &session,
        Action::Archive {
            project_id: pid.clone(),
        },
    );
    assert!(source.join("data.txt").exists());
    let app = session.app().unwrap();
    assert!(app.catalog.projects().unwrap().is_empty());
    assert_eq!(app.catalog.versions(&pid).unwrap().len(), 1);
    let again = session
        .call(Request::AddProject {
            name: "Reactivated".into(),
            path: source,
        })
        .unwrap();
    assert_eq!(again["id"], pid);
}
#[test]
fn changed_expired_invalid_and_unapproved_requests_are_rejected() {
    let (session, root, source) = setup();
    let project = session
        .call(Request::AddProject {
            name: "Fixture".into(),
            path: source.clone(),
        })
        .unwrap();
    let pid = project["id"].as_str().unwrap().to_owned();
    let vault = apply(
        &session,
        Action::Initialize {
            mount: root.join("mount"),
            name: "vault".into(),
        },
    );
    let vid = vault["id"].as_str().unwrap().to_owned();
    let plan = session
        .call(Request::Plan {
            action: Action::Sync {
                projects: vec![pid.clone()],
                vault_id: vid,
                message: String::new(),
            },
        })
        .unwrap();
    let token = plan["id"].as_str().unwrap().to_owned();
    std::fs::write(source.join("data.txt"), b"changed after plan").unwrap();
    assert_eq!(
        session
            .call(Request::Apply { plan_id: token })
            .unwrap_err()
            .code,
        "source_changed"
    );
    let archive = session
        .call(Request::Plan {
            action: Action::Archive { project_id: pid },
        })
        .unwrap();
    let token = archive["id"].as_str().unwrap().to_owned();
    session
        .plans
        .lock()
        .unwrap()
        .get_mut(&token)
        .unwrap()
        .created = Instant::now() - Duration::from_secs(121);
    assert_eq!(
        session
            .call(Request::Apply { plan_id: token })
            .unwrap_err()
            .code,
        "plan_expired"
    );
    session.busy.store(true, Ordering::SeqCst);
    assert_eq!(session.call(Request::Snapshot).unwrap_err().code, "busy");
    assert_eq!(session.call(Request::Cancel).unwrap()["requested"], true);
    session.busy.store(false, Ordering::SeqCst);
    assert!(
        session
            .call(Request::Preferences {
                preferences: Preferences {
                    language: "xx".into(),
                    theme: "dark".into(),
                    compact: false
                }
            })
            .is_err()
    );
    assert!(serde_json::from_value::<Request>(json!({"op":"shell","command":"anything"})).is_err());
}

#[test]
fn scan_cache_is_bounded_without_claiming_clean_from_a_truncated_sample() {
    let (session, _, _) = setup();
    let changes = (0..2000)
        .map(|i| weka_core::Change {
            kind: "modified".into(),
            path: format!("file-{i}.txt").into(),
            previous_path: None,
            size: Some(1),
        })
        .collect();
    let cached = session
        .remember_scan(
            "fixture",
            Scan {
                head: "a".repeat(40),
                branch: Some("main".into()),
                changes,
            },
        )
        .unwrap();
    assert_eq!(cached.total_changes, 2000);
    assert!(cached.scan.changes.len() <= 500);
    assert_eq!(cached.scan.changes.capacity(), cached.scan.changes.len());
    assert!(serde_json::to_vec(&cached).unwrap().len() < 160 * 1024);
    for _ in 0..70 {
        session
            .remember_scan(
                &weka_core::id(),
                Scan {
                    head: "a".repeat(40),
                    branch: None,
                    changes: Vec::new(),
                },
            )
            .unwrap();
    }
    assert!(session.scans.lock().unwrap().len() <= 64);
}

#[test]
fn replugged_volume_is_planned_but_a_replug_after_the_plan_is_refused() {
    struct Replug(Arc<Mutex<Drive>>);
    impl DriveProvider for Replug {
        fn drives(&self) -> Result<Vec<Drive>> {
            Ok(vec![self.0.lock().unwrap().clone()])
        }
        fn available_space(&self, _: &Path) -> Result<u64> {
            Ok(512 * 1024 * 1024)
        }
    }
    let (_, root, source) = setup();
    let live = FakeDrive {
        root: root.join("mount"),
    }
    .drives()
    .unwrap()
    .remove(0);
    let current = Arc::new(Mutex::new(live.clone()));
    let provider = Provider(Arc::new(Replug(current.clone())));
    let session = DesktopSession::new(root.join("data"), provider.clone()).unwrap();
    // Vault created during an earlier plug, under another kernel device number.
    let mut vault = VaultStorage { provider }
        .initialize(&live, "vault")
        .unwrap();
    vault.drive.device_id += 16;
    std::fs::write(
        vault.path.join("vault.json"),
        serde_json::to_vec_pretty(&vault).unwrap(),
    )
    .unwrap();
    Database::open(&root.join("data/catalog.sqlite"))
        .unwrap()
        .add_vault(&vault)
        .unwrap();
    let project = session
        .call(Request::AddProject {
            name: "Replug fixture".into(),
            path: source,
        })
        .unwrap();
    let sync = Action::Sync {
        projects: vec![project["id"].as_str().unwrap().into()],
        vault_id: vault.id,
        message: String::new(),
    };
    let stale = session
        .call(Request::Plan {
            action: sync.clone(),
        })
        .unwrap();
    current.lock().unwrap().device_id += 1;
    let refused = session.call(Request::Apply {
        plan_id: stale["id"].as_str().unwrap().into(),
    });
    assert_eq!(refused.unwrap_err().code, "drive_changed");
    *current.lock().unwrap() = live;
    let done = apply(&session, sync);
    assert_eq!(done["results"][0]["job"]["state"], "verified");
    let version_id = done["results"][0]["job"]["version"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    apply(
        &session,
        Action::Verify {
            version_id: version_id.clone(),
        },
    );
    let target = root.join("restored");
    apply(
        &session,
        Action::Restore {
            version_id,
            target: target.clone(),
        },
    );
    assert_eq!(
        std::fs::read(target.join("data.txt")).unwrap(),
        b"version one\n"
    );
}

struct MovableDrive(Arc<Mutex<Vec<Drive>>>);
impl DriveProvider for MovableDrive {
    fn drives(&self) -> Result<Vec<Drive>> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn available_space(&self, _: &Path) -> Result<u64> {
        Ok(512 * 1024 * 1024)
    }
}
fn code(result: Result<Value>) -> String {
    result.unwrap_err().code.to_string()
}
fn plan(session: &DesktopSession, action: Action) -> Result<Value> {
    session.call(Request::Plan { action })
}

#[test]
fn signed_disk_is_followed_to_another_mount_and_copies_are_refused() {
    let (_, root, source) = setup();
    let mut live = FakeDrive {
        root: root.join("mount"),
    }
    .drives()
    .unwrap()
    .remove(0);
    let drives = Arc::new(Mutex::new(vec![live.clone()]));
    let session = DesktopSession::new(
        root.join("data"),
        Provider(Arc::new(MovableDrive(drives.clone()))),
    )
    .unwrap();
    let project = session
        .call(Request::AddProject {
            name: "Signed".into(),
            path: source,
        })
        .unwrap();
    let vault = apply(
        &session,
        Action::Initialize {
            mount: live.mount_root.clone(),
            name: "vault".into(),
        },
    );
    assert_eq!(vault["signed"], true);
    let id = vault["id"].as_str().unwrap().to_owned();
    let state = |s: &DesktopSession| s.call(Request::Snapshot).unwrap()["signatures"][&id].clone();
    assert_eq!(state(&session), "valid");
    let sync = Action::Sync {
        projects: vec![project["id"].as_str().unwrap().into()],
        vault_id: id.clone(),
        message: String::new(),
    };
    let first = apply(&session, sync.clone());
    let version = first["results"][0]["job"]["version"]["id"]
        .as_str()
        .unwrap();

    // The same disk now appears under another folder (renamed, other session).
    let moved = root.join("mount-renamed");
    std::fs::rename(&live.mount_root, &moved).unwrap();
    live.mount_root = moved.clone();
    *drives.lock().unwrap() = vec![live.clone()];
    assert_eq!(state(&session), "valid");
    let target = root.join("restored-after-move");
    apply(
        &session,
        Action::Restore {
            version_id: version.into(),
            target: target.clone(),
        },
    );
    assert_eq!(
        std::fs::read(target.join("data.txt")).unwrap(),
        b"version one\n"
    );

    // Two volumes claiming one identity are ambiguous: nothing is followed.
    let twin = root.join("twin");
    std::fs::rename(&moved, &twin).unwrap();
    std::fs::create_dir(&moved).unwrap();
    let mut ambiguous = live.clone();
    ambiguous.mount_root = twin.clone();
    *drives.lock().unwrap() = vec![ambiguous.clone(), live.clone()];
    session.call(Request::Snapshot).unwrap();
    assert!(plan(&session, sync.clone()).is_err());
    std::fs::remove_dir(&moved).unwrap();
    std::fs::rename(&twin, &moved).unwrap();
    *drives.lock().unwrap() = vec![live.clone()];
    assert_eq!(state(&session), "valid");

    // An altered signature blocks new backups, never an existing restoration.
    let file = moved.join("vault/signature.json");
    let original = std::fs::read_to_string(&file).unwrap();
    let mut altered: Value = serde_json::from_str(&original).unwrap();
    altered["signed_at_ms"] = 1.into();
    std::fs::write(&file, altered.to_string()).unwrap();
    assert_eq!(state(&session), "invalid");
    assert_eq!(code(plan(&session, sync.clone())), "disk_signature");
    plan(
        &session,
        Action::Restore {
            version_id: version.into(),
            target: root.join("still-restorable"),
        },
    )
    .unwrap();
    // Signing again is an explicit, confirmed action.
    apply(
        &session,
        Action::Sign {
            vault_id: id.clone(),
        },
    );
    assert_eq!(state(&session), "valid");

    // Without this computer's key, the disk is reported as signed elsewhere.
    std::fs::rename(root.join("data/disk.key"), root.join("data/kept.key")).unwrap();
    assert_eq!(state(&session), "other_installation");
    assert_eq!(code(plan(&session, sync.clone())), "disk_signature");
    std::fs::rename(root.join("data/kept.key"), root.join("data/disk.key")).unwrap();
    // A disk prepared before signatures existed is signed on its next backup.
    std::fs::remove_file(&file).unwrap();
    assert_eq!(state(&session), "unsigned");
    assert_eq!(
        apply(&session, sync)["results"][0]["job"]["state"],
        "verified"
    );
    assert_eq!(state(&session), "valid");
    use std::os::unix::fs::PermissionsExt;
    let mode = root.join("data/disk.key").metadata().unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    let secret = std::fs::read_to_string(root.join("data/disk.key")).unwrap();
    assert!(!std::fs::read_to_string(&file).unwrap().contains(&secret));
}

#[test]
fn disks_are_listed_while_another_task_is_active() {
    let (session, _, _) = setup();
    session.busy.store(true, Ordering::SeqCst);
    let seen = session.call(Request::Disks).unwrap();
    assert_eq!(seen["volumes"][0]["drive"]["volume_id"], "synthetic-volume");
    assert_eq!(code(session.call(Request::Snapshot)), "busy");
}

#[test]
fn plain_folder_becomes_a_local_repository_with_history_and_backup() {
    let (session, root, _) = setup();
    let vault = apply(
        &session,
        Action::Initialize {
            mount: root.join("mount"),
            name: "vault".into(),
        },
    );
    let vault_id = vault["id"].as_str().unwrap().to_owned();
    let folder = root.join("plain folder");
    std::fs::create_dir_all(folder.join("node_modules/lib")).unwrap();
    std::fs::write(folder.join("node_modules/lib/x.js"), "x").unwrap();
    std::fs::write(folder.join("README.md"), "# Bonjour\n").unwrap();
    std::fs::write(folder.join(".env"), "SYNTHETIC=1\n").unwrap();
    let add = session.call(Request::AddProject {
        name: "Plain".into(),
        path: folder.clone(),
    });
    assert_eq!(code(add), "not_a_repository");
    assert!(!folder.join(".git").exists());
    let create = Action::CreateRepo {
        name: "Plain".into(),
        path: folder.clone(),
        message: "Première version".into(),
    };
    let preview = plan(&session, create.clone()).unwrap()["preview"].clone();
    assert_eq!(preview["files_total"], 2);
    assert_eq!(preview["sensitive"], json!([".env"]));
    assert_eq!(preview["ignored"], json!(["node_modules"]));
    assert!(!folder.join(".git").exists(), "A preview writes nothing");
    let project = apply(&session, create);
    let id = project["id"].as_str().unwrap().to_owned();
    let details = || {
        session
            .call(Request::Details {
                project_id: id.clone(),
            })
            .unwrap()
    };
    let first = details();
    assert_eq!(first["readme"], "# Bonjour\n");
    assert_eq!(first["files"], json!([".env", "README.md"]));
    assert_eq!(first["commits"][0]["message"], "Première version");
    let record = |vault_id: Option<String>| Action::Commit {
        project_id: id.clone(),
        message: "Titre corrigé".into(),
        vault_id,
    };
    assert_eq!(code(plan(&session, record(None))), "nothing_to_record");

    std::fs::write(folder.join("README.md"), "# Bonsoir\n").unwrap();
    let stale = plan(&session, record(Some(vault_id.clone()))).unwrap();
    std::fs::write(folder.join("README.md"), "# Bonsoir à tous\n").unwrap();
    let refused = session.call(Request::Apply {
        plan_id: stale["id"].as_str().unwrap().into(),
    });
    assert_eq!(code(refused), "source_changed");
    let done = apply(&session, record(Some(vault_id)));
    assert_eq!(done["results"][0]["job"]["state"], "verified");
    let second = details();
    assert_eq!(second["commits"].as_array().unwrap().len(), 2);
    assert_eq!(second["versions"][0]["git_commit_id"], done["commit"]);
    let shown = session
        .call(Request::CommitDiff {
            project_id: id.clone(),
            commit: done["commit"].as_str().unwrap().into(),
        })
        .unwrap();
    assert!(
        shown["text"]
            .as_str()
            .unwrap()
            .contains("+# Bonsoir à tous")
    );
    let text = session.call(Request::File {
        project_id: id.clone(),
        path: "README.md".into(),
    });
    assert_eq!(text.unwrap()["text"], "# Bonsoir à tous\n");
    for commit in ["--help", "HEAD", ""] {
        let request = Request::CommitDiff {
            project_id: id.clone(),
            commit: commit.into(),
        };
        assert_eq!(code(session.call(request)), "invalid_data");
    }
}

#[test]
fn folders_holding_another_repository_are_not_swallowed() {
    let (session, root, source) = setup();
    let create = |path: PathBuf| Action::CreateRepo {
        name: "Outer".into(),
        path,
        message: "First".into(),
    };
    let outer = root.join("outer");
    std::fs::create_dir(&outer).unwrap();
    assert_eq!(code(plan(&session, create(outer.clone()))), "folder_empty");
    std::fs::write(outer.join("a.txt"), "a").unwrap();
    std::fs::rename(&source, outer.join("inner")).unwrap();
    assert_eq!(
        code(plan(&session, create(outer.clone()))),
        "nested_repository"
    );
    let inside = outer.join("inner/sub");
    std::fs::create_dir(&inside).unwrap();
    std::fs::write(inside.join("b.txt"), "b").unwrap();
    assert_eq!(code(plan(&session, create(inside))), "git_root");
    assert!(!outer.join(".git").exists());
}

#[test]
fn new_catalogue_follows_the_computer_language_and_theme() {
    for (locale, expected) in [
        ("fr_CD.UTF-8", "fr"),
        ("fr", "fr"),
        ("en_US.UTF-8", "en"),
        ("de_DE.UTF-8", "en"),
        ("C.UTF-8", "en"),
        ("frp_IT", "en"),
    ] {
        assert_eq!(interface_language(locale), expected, "{locale}");
    }
    let automatic: Preferences =
        serde_json::from_value(json!({"language":"auto","theme":"auto","compact":false})).unwrap();
    assert!(automatic.validate().is_ok());
}

/// A trapped disk must be refused quickly, never freeze the application.
#[test]
fn pipes_and_huge_files_on_the_disk_are_refused_without_blocking() {
    for (file, huge) in [
        ("vault.json", false),
        ("vault.json", true),
        ("signature.json", false),
        ("signature.json", true),
        (".weka.lock", false),
    ] {
        let (session, root, source) = setup();
        let project = session
            .call(Request::AddProject {
                name: "Trapped".into(),
                path: source,
            })
            .unwrap();
        let vault = apply(
            &session,
            Action::Initialize {
                mount: root.join("mount"),
                name: "vault".into(),
            },
        );
        let path = root.join("mount/vault").join(file);
        if path.exists() {
            std::fs::rename(&path, root.join("kept")).unwrap();
        }
        if huge {
            // Sparse: announces 1 TiB without using the disk.
            let file = std::fs::File::create(&path).unwrap();
            file.set_len(1 << 40).unwrap();
        } else {
            let made = Command::new("/usr/bin/mkfifo").arg(&path).status().unwrap();
            assert!(made.success());
        }
        let action = Action::Sync {
            projects: vec![project["id"].as_str().unwrap().into()],
            vault_id: vault["id"].as_str().unwrap().into(),
            message: String::new(),
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            session.call(Request::Snapshot).unwrap();
            let refused = plan(&session, action)
                .and_then(|plan| {
                    session.call(Request::Apply {
                        plan_id: plan["id"].as_str().unwrap().into(),
                    })
                })
                .map_or(true, |done| !done["results"][0]["error"].is_null());
            sender.send(refused).unwrap();
        });
        let refused = receiver
            .recv_timeout(Duration::from_secs(20))
            .unwrap_or_else(|_| panic!("{file} blocked the application"));
        assert!(refused, "{file} was accepted");
    }
}

#[test]
fn previews_name_what_gitignore_leaves_out() {
    let (session, root, _source) = setup();
    let vault = apply(
        &session,
        Action::Initialize {
            mount: root.join("mount"),
            name: "vault".into(),
        },
    );
    let folder = root.join("studio");
    for dir in ["exports", "node_modules/x", "scripts"] {
        std::fs::create_dir_all(folder.join(dir)).unwrap();
    }
    std::fs::write(
        folder.join(".gitignore"),
        "exports/*\nnode_modules/\n*.mov\n",
    )
    .unwrap();
    std::fs::write(folder.join("exports/film.mp4"), vec![1u8; 5000]).unwrap();
    std::fs::write(folder.join("prise é.mov"), vec![2u8; 300]).unwrap();
    std::fs::write(folder.join("node_modules/x/a.js"), "x").unwrap();
    std::fs::write(folder.join("scripts/a.py"), "print(1)\n").unwrap();
    let expected = json!({"total":2,"bytes":5300,"paths":["exports","prise é.mov"]});
    let preview = |action: Action| {
        let plan = session.call(Request::Plan { action }).unwrap();
        plan["preview"].clone()
    };
    let create = Action::CreateRepo {
        name: "Studio".into(),
        path: folder.clone(),
        message: "Première".into(),
    };
    assert_eq!(preview(create.clone())["left_out"], expected);
    assert!(!folder.join(".git").exists(), "A preview writes nothing");
    let id = apply(&session, create)["id"].as_str().unwrap().to_owned();
    let vault_id = vault["id"].as_str().unwrap().to_owned();
    let sync = preview(Action::Sync {
        projects: vec![id.clone()],
        vault_id,
        message: String::new(),
    });
    assert_eq!(sync["projects"][0]["left_out"], expected);
    std::fs::write(folder.join("scripts/a.py"), "print(2)\n").unwrap();
    let commit = preview(Action::Commit {
        project_id: id,
        message: "Deux".into(),
        vault_id: None,
    });
    assert_eq!(commit["left_out"], expected);
}

#[test]
fn a_snapshot_preview_names_every_shortcut() {
    let (session, _root, source) = setup();
    std::fs::create_dir(source.join("media")).unwrap();
    std::os::unix::fs::symlink("/nowhere", source.join("media/assets")).unwrap();
    std::os::unix::fs::symlink("data.txt", source.join("raccourci")).unwrap();
    let links = |exclusions: Vec<PathBuf>| {
        let action = Action::Register {
            name: "Liens".into(),
            path: source.clone(),
            mode: ProjectMode::Snapshot,
            exclusions,
        };
        let plan = session.call(Request::Plan { action }).unwrap();
        plan["preview"]["links"].clone()
    };
    assert_eq!(links(vec![]), json!(["media/assets", "raccourci"]));
    assert_eq!(
        links(vec!["media/assets".into(), "raccourci".into()]),
        json!([])
    );
    let project = weka_core::Project {
        id: weka_core::id(),
        name: "Liens".into(),
        path: source.clone(),
        mode: ProjectMode::Snapshot,
        archived: false,
        exclusions: vec!["raccourci".into()],
    };
    let error = weka_scanner::tree::inspect(&project, false).unwrap_err();
    assert_eq!(error.code, "symlink");
    assert!(error.message.ends_with("media/assets"));
}
