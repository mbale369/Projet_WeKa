//! Synthetic bootstrap only; never compiled into the production server.
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};
use weka_application::{Action, DesktopSession, Provider, Request};
use weka_core::{
    Catalog, Drive, DriveProvider, GitEngine, ProjectMode, Result, Secret, SecretStore,
    SnapshotEngine,
};
struct FixtureDrive(Drive);
impl DriveProvider for FixtureDrive {
    fn drives(&self) -> Result<Vec<Drive>> {
        Ok(vec![self.0.clone()])
    }
    fn available_space(&self, _: &Path) -> Result<u64> {
        Ok(512 * 1024 * 1024)
    }
}
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("/usr/bin/git")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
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
    assert!(out.status.success(), "Synthetic Git preparation failed");
}
fn apply(session: &DesktopSession, action: Action) -> Value {
    let plan = session.call(Request::Plan { action }).unwrap();
    session
        .call(Request::Apply {
            plan_id: plan["id"].as_str().unwrap().into(),
        })
        .unwrap()
}
fn load(
    root: &Path,
    context: &Path,
) -> (
    DesktopSession,
    Value,
    weka_core::Vault,
    Arc<weka_snapshot::Kopia>,
) {
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(root.join("fixture.json")).unwrap()).unwrap();
    let primary: weka_core::Vault =
        serde_json::from_slice(&std::fs::read(root.join("volume/vault/vault.json")).unwrap())
            .unwrap();
    assert_eq!(primary.path, root.join("volume/vault"));
    assert_eq!(primary.drive.mount_root, root.join("volume"));
    let secrets = Arc::new(weka_security::secrets::MemorySecrets::default());
    let secret = Secret::new(std::env::var("WEKA_MCP_FIXTURE_PASSWORD").unwrap()).unwrap();
    for entry in std::fs::read_dir(root.join("volume")).unwrap() {
        let entry = entry.unwrap();
        weka_security::no_symlinks(&entry.path()).unwrap();
        let v: weka_core::Vault =
            serde_json::from_slice(&std::fs::read(entry.path().join("vault.json")).unwrap())
                .unwrap();
        assert_eq!(v.path, entry.path());
        secrets.put(&v.id, &secret).unwrap();
    }
    let engine =
        Arc::new(weka_snapshot::Kopia::installed(context.join("snapshot-state"), secrets).unwrap());
    let session = DesktopSession::new(
        context.to_owned(),
        Provider(Arc::new(FixtureDrive(primary.drive.clone()))),
    )
    .unwrap()
    .with_snapshot_engine(engine.clone());
    (session, manifest, primary, engine)
}
fn operation(root: &Path, operation: &str) {
    let context = if operation == "recover" {
        root.join("recovery-context")
    } else {
        root.join("data")
    };
    let (session, manifest, primary, engine) = load(root, &context);
    let projects = manifest["projects"].as_array().unwrap();
    let ids: Vec<String> = projects
        .iter()
        .map(|p| p["id"].as_str().unwrap().into())
        .collect();
    match operation {
        "sync-all" => {
            let value = apply(
                &session,
                Action::Sync {
                    projects: ids,
                    vault_id: primary.id,
                    message: "reliability fixture".into(),
                },
            );
            assert!(
                value["results"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|r| r["job"]["state"] == "verified")
            );
            println!("{}", json!({"synced":true}));
        }
        "recover" => {
            let target = root.join("recovered-catalog");
            let preview = session
                .preview_catalogue_recovery(&primary, &target, &[])
                .unwrap();
            assert!(!target.exists());
            assert_eq!(preview["versions"], 3);
            assert_eq!(
                session
                    .recover_catalogue(&primary, &target, &[], false)
                    .unwrap_err()
                    .code,
                "confirmation_required"
            );
            let summary = session
                .recover_catalogue(&primary, &target, &[], true)
                .unwrap();
            let db =
                weka_database::Database::open_read_only(&target.join("catalog.sqlite")).unwrap();
            assert!(db.all_projects().unwrap().iter().all(|p| p.archived));
            let recovered = DesktopSession::new(
                target,
                Provider(Arc::new(FixtureDrive(primary.drive.clone()))),
            )
            .unwrap()
            .with_snapshot_engine(engine);
            let mut restored = Vec::new();
            for p in projects {
                let version = db.versions(p["id"].as_str().unwrap()).unwrap()[0].clone();
                assert!(version.recovered);
                let path = root
                    .join("restores")
                    .join(format!("recovered-{}", p["mode"].as_str().unwrap()));
                apply(
                    &recovered,
                    Action::Restore {
                        version_id: version.id,
                        target: path.clone(),
                    },
                );
                for name in ["model.txt", "model.bin"] {
                    assert_eq!(
                        std::fs::read(path.join(name)).unwrap(),
                        std::fs::read(Path::new(p["source"].as_str().unwrap()).join(name)).unwrap()
                    );
                }
                restored.push(p["mode"].clone());
            }
            println!(
                "{}",
                json!({"recovered":true,"summary":summary,"restored_exactly":restored,"original_catalogue_not_used_by_recovery":true})
            );
        }
        "verify-corrupt-copy" => {
            let p = projects.iter().find(|p| p["mode"] == "git").unwrap();
            let db =
                weka_database::Database::open_read_only(&root.join("data/catalog.sqlite")).unwrap();
            let v = db
                .version(&db.versions(p["id"].as_str().unwrap()).unwrap()[0].id)
                .unwrap();
            let copy = root.join("copied-bare");
            assert_eq!(
                std::fs::read(copy.join("FIXTURE_COPY_MARKER")).unwrap(),
                b"new corruption copy only"
            );
            let git = weka_git::Git::installed().unwrap();
            assert!(git.verify(&copy, &v).is_err());
            git.verify(
                &primary
                    .path
                    .join("git")
                    .join(format!("{}.git", v.project_id)),
                &v,
            )
            .unwrap();
            println!(
                "{}",
                json!({"corruption_detected":true,"original_git_verified":true})
            );
        }
        "reject-corrupt-recovery" => {
            let copy = root.join("volume/copied-vault");
            assert_eq!(
                std::fs::read(copy.join("FIXTURE_COPY_MARKER")).unwrap(),
                b"new recovery corruption copy only"
            );
            let vault: weka_core::Vault =
                serde_json::from_slice(&std::fs::read(copy.join("vault.json")).unwrap()).unwrap();
            assert_eq!(vault.path, copy);
            let target = root.join("corrupt-recovery-target");
            let error = session
                .recover_catalogue(&vault, &target, &[], true)
                .unwrap_err();
            assert_eq!(error.code, "integrity");
            assert!(!target.exists());
            println!(
                "{}",
                json!({"corrupt_manifest_refused":true,"catalogue_not_published":true})
            );
        }
        "hold-claimed" | "assert-claimed" => {
            let scope = weka_application::AgentScope {
                projects: ids.iter().cloned().collect(),
                vaults: std::collections::HashSet::from([primary.id.clone()]),
                restore_roots: vec![root.join("restores")],
            };
            if operation == "hold-claimed" {
                let planned = session
                    .create_agent_plan(
                        Action::Sync {
                            projects: vec![ids[0].clone()],
                            vault_id: primary.id,
                            message: "claimed crash fixture".into(),
                        },
                        &scope,
                    )
                    .unwrap();
                let id = planned["plan_id"].as_str().unwrap();
                let review = session.review_agent_plan(id).unwrap();
                session
                    .approve_reviewed_agent_plan(id, &review.reviewed_digest)
                    .unwrap();
                weka_database::PlanStore::open(&context, false)
                    .unwrap()
                    .claim(id, &review.reviewed_digest)
                    .unwrap();
                std::fs::write(
                    root.join("claimed-ready.json"),
                    json!({"plan_id":id}).to_string(),
                )
                .unwrap();
                std::thread::sleep(std::time::Duration::from_secs(60));
            } else {
                let value: Value = serde_json::from_slice(
                    &std::fs::read(root.join("claimed-ready.json")).unwrap(),
                )
                .unwrap();
                let id = value["plan_id"].as_str().unwrap();
                assert_eq!(
                    session.agent_plan_status(id, &scope).unwrap()["status"],
                    "claimed"
                );
                assert_eq!(
                    session
                        .execute_agent_plan(id, &scope, "sync_project")
                        .unwrap_err()
                        .code,
                    "approval_required"
                );
                println!(
                    "{}",
                    json!({"claimed_preserved":true,"replay_refused":true})
                );
            }
        }
        "bench-init" => {
            let mut vaults = Vec::new();
            for i in 0..4 {
                let v = apply(
                    &session,
                    Action::Initialize {
                        mount: root.join("volume"),
                        name: format!("bench-{i}"),
                    },
                );
                let id = v["id"].as_str().unwrap();
                let plan = session
                    .call(Request::Plan {
                        action: Action::SetupSnapshots {
                            vault_id: id.into(),
                        },
                    })
                    .unwrap();
                session
                    .call(Request::ApplySecret {
                        plan_id: plan["id"].as_str().unwrap().into(),
                        password: Secret::new(std::env::var("WEKA_MCP_FIXTURE_PASSWORD").unwrap())
                            .unwrap(),
                        recovery_ack: true,
                    })
                    .unwrap();
                vaults.push(v);
            }
            std::fs::write(
                root.join("bench-vaults.json"),
                serde_json::to_vec(&vaults).unwrap(),
            )
            .unwrap();
            println!("{}", json!({"bench_vaults_ready":4}));
        }
        "bench" => {
            let case = std::env::args().nth(3).unwrap();
            let i: usize = std::env::args().nth(4).unwrap().parse().unwrap();
            assert!(i < 4);
            let vaults: Vec<weka_core::Vault> =
                serde_json::from_slice(&std::fs::read(root.join("bench-vaults.json")).unwrap())
                    .unwrap();
            let vault = &vaults[i];
            let p = projects.iter().find(|p| p["mode"] == "snapshot").unwrap();
            let db =
                weka_database::Database::open_read_only(&root.join("data/catalog.sqlite")).unwrap();
            let project = db.project(p["id"].as_str().unwrap()).unwrap();
            let started = std::time::Instant::now();
            let result = match case.as_str() {
                "metadata" | "hash" => {
                    let stamp = engine.inspect_source(&project, case == "hash").unwrap();
                    json!({"source_bytes":stamp.bytes,"entries":stamp.entries.len()})
                }
                "first" | "incremental" => {
                    let result = apply(
                        &session,
                        Action::Sync {
                            projects: vec![project.id.clone()],
                            vault_id: vault.id.clone(),
                            message: format!("bench-{case}"),
                        },
                    );
                    assert_eq!(result["results"][0]["job"]["state"], "verified");
                    json!({"verified":true})
                }
                "restore" => {
                    let version = db
                        .versions(&project.id)
                        .unwrap()
                        .into_iter()
                        .find(|v| v.vault_id == vault.id)
                        .unwrap();
                    let target = root.join("restores").join(format!("bench-{i}"));
                    apply(
                        &session,
                        Action::Restore {
                            version_id: version.id,
                            target: target.clone(),
                        },
                    );
                    assert_eq!(
                        std::fs::read(target.join("model.bin")).unwrap(),
                        std::fs::read(project.path.join("model.bin")).unwrap()
                    );
                    json!({"restored_exactly":true})
                }
                _ => panic!("Unknown bounded benchmark case"),
            };
            println!(
                "{}",
                json!({"case":case,"operation_seconds":started.elapsed().as_secs_f64(),"result":result})
            );
        }
        _ => panic!("Unsupported fixture operation"),
    }
}
fn main() {
    use std::os::unix::fs::MetadataExt;
    let root = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("Explicit fixture directory required"),
    )
    .canonicalize()
    .unwrap();
    let approved = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.weka-test-runs")
        .canonicalize()
        .unwrap();
    assert!(
        root.starts_with(&approved) && root != approved,
        "Fixture-only location required"
    );
    if let Some(step) = std::env::args().nth(2) {
        operation(&root, &step);
        return;
    }
    let volume = root.join("volume");
    std::fs::create_dir(&volume).unwrap();
    let restores = root.join("restores");
    std::fs::create_dir(&restores).unwrap();
    let drive = Drive {
        volume_id: "agent-integration-fixture".into(),
        mount_root: volume.clone(),
        device_id: volume.metadata().unwrap().dev(),
        filesystem: "ext4".into(),
        external: true,
        read_only: false,
    };
    let secrets = Arc::new(weka_security::secrets::MemorySecrets::default());
    let engine = weka_snapshot::Kopia::installed(root.join("snapshot-state"), secrets).unwrap();
    let session = DesktopSession::new(root.join("data"), Provider(Arc::new(FixtureDrive(drive))))
        .unwrap()
        .with_snapshot_engine(Arc::new(engine));
    let vault = apply(
        &session,
        Action::Initialize {
            mount: volume.clone(),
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
            password: Secret::new(
                std::env::var("WEKA_MCP_FIXTURE_PASSWORD")
                    .expect("Synthetic password environment required"),
            )
            .unwrap(),
            recovery_ack: true,
        })
        .unwrap();
    let mut projects = Vec::new();
    for (mode, name) in [
        (ProjectMode::Git, "git"),
        (ProjectMode::Snapshot, "snapshot"),
        (ProjectMode::Hybrid, "hybrid"),
    ] {
        let source = root.join(format!("source-{name}"));
        std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join("model.txt"), b"synthetic baseline\n").unwrap();
        std::fs::write(
            source.join("model.bin"),
            (0u8..=255).cycle().take(8192).collect::<Vec<_>>(),
        )
        .unwrap();
        std::fs::create_dir(source.join("cache")).unwrap();
        std::fs::write(source.join("cache/excluded.tmp"), b"synthetic cache").unwrap();
        if mode != ProjectMode::Snapshot {
            git(&source, &["init", "--initial-branch=main", "--template="]);
            git(&source, &["add", "--all"]);
            git(&source, &["commit", "-m", "synthetic baseline"]);
        }
        if mode == ProjectMode::Hybrid {
            std::fs::write(source.join("model.txt"), b"uncommitted synthetic hybrid\n").unwrap();
        }
        let project = if mode == ProjectMode::Git {
            session
                .call(Request::AddProject {
                    name: format!("MCP {name}"),
                    path: source.clone(),
                })
                .unwrap()
        } else {
            apply(
                &session,
                Action::Register {
                    name: format!("MCP {name}"),
                    path: source.clone(),
                    mode,
                    exclusions: vec!["cache".into()],
                },
            )
        };
        projects.push(json!({"id":project["id"],"mode":name,"source":source}));
    }
    let manifest = json!({"data_dir":session.data_dir,"volume":volume,"restore_root":restores,"vault_id":vault_id,"projects":projects});
    std::fs::write(root.join("fixture.json"), format!("{manifest}\n")).unwrap();
    println!("{}", json!({"fixture_ready":true}));
}
