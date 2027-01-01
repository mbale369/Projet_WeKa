use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use std::{
    io::{BufRead, IsTerminal, Read, Write},
    path::Path,
};
use weka_core::{Catalog, DriveProvider, Error, ProjectMode, Result, Secret, Service};
use weka_storage::{VaultStorage, native_drives};

#[derive(Parser)]
#[command(
    name = "weka",
    version,
    about = "WeKa Smart Storage: Git/Snapshot/Hybrid; no auto-commit or prune"
)]
struct Args {
    #[arg(long, global = true)]
    json: bool,
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Recover validated immutable versions into a new catalogue, never in place.
    RecoverCatalogue {
        #[arg(long)]
        vault_json: PathBuf,
        #[arg(long)]
        target_data_dir: PathBuf,
        #[arg(long)]
        project_map: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        confirm: bool,
    },
    /// Human review of agent requests; approval requires an interactive terminal.
    AgentPlan {
        #[command(subcommand)]
        command: AgentPlanCommand,
    },
    Project {
        #[command(subcommand)]
        command: ProjectCommand,
    },
    Drive {
        #[command(subcommand)]
        command: DriveCommand,
    },
    Vault {
        #[command(subcommand)]
        command: VaultCommand,
    },
    Scan {
        project_id: String,
    },
    Sync {
        project_id: String,
        #[arg(long)]
        vault: String,
        #[arg(long)]
        confirm: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long, default_value = "")]
        message: String,
    },
    Versions {
        project_id: String,
    },
    Restore {
        version_id: String,
        #[arg(long)]
        target: PathBuf,
        #[arg(long)]
        confirm: bool,
    },
    Jobs,
    Resume {
        job_id: String,
        #[arg(long)]
        confirm: bool,
    },
}
#[derive(Subcommand)]
enum AgentPlanCommand {
    Show { plan_id: String },
    Approve { plan_id: String },
    Reject { plan_id: String },
}
fn agent_plan_command(dir: &Path, command: &AgentPlanCommand) -> Result<serde_json::Value> {
    weka_security::no_symlinks(dir)?;
    if !dir.is_dir() {
        return Err(Error::new("data_dir", "Existing data directory required"));
    }
    let session = weka_application::DesktopSession::native(dir.to_owned())?;
    let (id, verb) = match command {
        AgentPlanCommand::Show { plan_id } => {
            return Ok(serde_json::to_value(session.review_agent_plan(plan_id)?)?);
        }
        AgentPlanCommand::Approve { plan_id } => (plan_id, "APPROVE"),
        AgentPlanCommand::Reject { plan_id } => (plan_id, "REJECT"),
    };
    if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return Err(Error::new(
            "interactive_required",
            "Human approval requires interactive stdin and stderr; no --confirm shortcut",
        ));
    }
    let reviewed = session.review_agent_plan(id)?;
    eprintln!("{}", visible(&serde_json::to_string_pretty(&reviewed)?));
    eprintln!("Type exactly {verb} {id} to decide this specific plan. Anything else refuses.");
    std::io::stderr().flush()?;
    let mut decision = String::new();
    std::io::stdin().lock().take(128).read_line(&mut decision)?;
    if decision.trim_end_matches(['\r', '\n']) != format!("{verb} {id}") {
        return Err(Error::new(
            "approval_declined",
            "Human decision did not match",
        ));
    }
    if verb == "APPROVE" {
        session.approve_reviewed_agent_plan(id, &reviewed.reviewed_digest)?;
    } else {
        weka_database::PlanStore::open(dir, false)?.reject(id)?;
    }
    Ok(serde_json::json!({"plan_id":id,"status":if verb=="APPROVE"{"approved"}else{"rejected"}}))
}
#[derive(Subcommand)]
enum ProjectCommand {
    List,
    Add {
        #[arg(long)]
        name: String,
        #[arg(long)]
        path: PathBuf,
        #[arg(long, value_enum, default_value = "git")]
        mode: Mode,
        #[arg(long = "exclude")]
        exclusions: Vec<PathBuf>,
        #[arg(long)]
        confirm_smart_format: bool,
    },
}
#[derive(Subcommand)]
enum DriveCommand {
    List,
}
#[derive(Subcommand)]
enum VaultCommand {
    Init {
        #[arg(long)]
        mount: PathBuf,
        #[arg(long)]
        name: String,
        #[arg(long)]
        confirm: bool,
    },
    Snapshots {
        vault_id: String,
        #[arg(long)]
        confirm: bool,
        #[arg(long)]
        ack_recovery: bool,
    },
}
#[derive(Clone, Copy, ValueEnum)]
enum Mode {
    Git,
    Snapshot,
    Hybrid,
}
impl From<Mode> for ProjectMode {
    fn from(value: Mode) -> Self {
        match value {
            Mode::Git => Self::Git,
            Mode::Snapshot => Self::Snapshot,
            Mode::Hybrid => Self::Hybrid,
        }
    }
}
fn snapshot_engine(dir: &Path) -> Result<weka_snapshot::Kopia> {
    weka_snapshot::Kopia::installed(
        dir.join("snapshot-state"),
        weka_security::secrets::native_secret_store()?,
    )
}
fn run(args: Args) -> Result<serde_json::Value> {
    if matches!(args.command, Command::Drive { .. }) {
        return Ok(serde_json::to_value(native_drives()?.drives()?)?);
    }
    let dir = match args.data_dir {
        Some(path) => path,
        None => weka_security::default_data_dir()?,
    };
    if !dir.is_absolute() {
        return Err(Error::new("unsafe_path", "Data directory must be absolute"));
    }
    if let Command::RecoverCatalogue {
        vault_json,
        target_data_dir,
        project_map,
        dry_run,
        confirm,
    } = &args.command
    {
        if !dry_run && !confirm {
            return Err(Error::new(
                "confirmation_required",
                "Recovery requires --dry-run or explicit --confirm",
            ));
        }
        fn bounded_value<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
            let path = weka_security::no_symlinks(path)?;
            if !path.metadata()?.is_file() {
                return Err(Error::new(
                    "recovery_metadata",
                    "Recovery input must be a regular file",
                ));
            }
            let mut bytes = Vec::new();
            std::fs::File::open(path)?
                .take(1024 * 1024 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > 1024 * 1024 {
                return Err(Error::new(
                    "recovery_limit",
                    "Recovery input exceeds one MiB",
                ));
            }
            Ok(serde_json::from_slice(&bytes)?)
        }
        let vault: weka_core::Vault = bounded_value(vault_json)?;
        let bindings: Vec<weka_application::RecoveryBinding> = match project_map {
            Some(path) => bounded_value(path)?,
            None => Vec::new(),
        };
        let session = weka_application::DesktopSession::native(dir)?;
        return if *dry_run {
            session.preview_catalogue_recovery(&vault, target_data_dir, &bindings)
        } else {
            session.recover_catalogue(&vault, target_data_dir, &bindings, *confirm)
        };
    }
    if let Command::AgentPlan { command } = &args.command {
        return agent_plan_command(&dir, command);
    }
    let git = weka_git::Git::installed()?;
    let provider = native_drives()?;
    let dir = weka_security::create_private_directories(&dir)?;
    let mut app = Service {
        catalog: weka_database::Database::open(&dir.join("catalog.sqlite"))?,
        git,
        scanner: weka_scanner::MetadataScanner,
        storage: VaultStorage { provider },
    };
    match args.command {
        Command::RecoverCatalogue { .. } => unreachable!(),
        Command::AgentPlan { .. } => unreachable!(),
        Command::Project {
            command: ProjectCommand::List,
        } => Ok(serde_json::to_value(app.catalog.projects()?)?),
        Command::Project {
            command:
                ProjectCommand::Add {
                    name,
                    path,
                    mode,
                    exclusions,
                    confirm_smart_format,
                },
        } => {
            let mode = ProjectMode::from(mode);
            let project = if mode == ProjectMode::Git {
                if !exclusions.is_empty() {
                    return Err(Error::new(
                        "unsafe_exclusion",
                        "Use .gitignore for Git exclusions",
                    ));
                }
                app.register(name, path)?
            } else {
                let engine = snapshot_engine(&dir)?;
                app.register_mode(name, path, mode, exclusions, &engine, confirm_smart_format)?
            };
            Ok(serde_json::to_value(project)?)
        }
        Command::Scan { project_id } => {
            weka_core::valid_id(&project_id)?;
            let p = app.catalog.project(&project_id)?;
            Ok(serde_json::to_value(if p.mode == ProjectMode::Git {
                app.scan(&project_id)?
            } else {
                app.scan_with_snapshots(&project_id, &snapshot_engine(&dir)?)?
            })?)
        }
        Command::Versions { project_id } => {
            weka_core::valid_id(&project_id)?;
            Ok(serde_json::to_value(app.catalog.versions(&project_id)?)?)
        }
        Command::Jobs => Ok(serde_json::to_value(app.catalog.jobs()?)?),
        Command::Resume { job_id, confirm } => Ok(serde_json::to_value(app.resume_snapshot_job(
            &job_id,
            &snapshot_engine(&dir)?,
            confirm,
        )?)?),
        Command::Vault {
            command:
                VaultCommand::Snapshots {
                    vault_id,
                    confirm,
                    ack_recovery,
                },
        } => {
            if !confirm || !ack_recovery {
                return Err(Error::new(
                    "confirmation_required",
                    "Confirm setup and recovery-secret retention",
                ));
            }
            if std::io::stdin().is_terminal() {
                return Err(Error::new(
                    "secret_stdin",
                    "Supply the recovery password through non-echoing stdin, never argv",
                ));
            }
            let mut value = String::new();
            std::io::stdin().take(1026).read_to_string(&mut value)?;
            if value.ends_with('\n') {
                value.pop();
                if value.ends_with('\r') {
                    value.pop();
                }
            }
            let secret = Secret::new(value)?;
            app.initialize_snapshots(
                &vault_id,
                &snapshot_engine(&dir)?,
                &secret,
                confirm,
                ack_recovery,
            )?;
            Ok(serde_json::json!({"snapshot_repository_ready":true,"vault_id":vault_id}))
        }
        Command::Vault {
            command:
                VaultCommand::Init {
                    mount,
                    name,
                    confirm,
                },
        } => {
            if !confirm {
                return Err(Error::new(
                    "confirmation_required",
                    "Vault initialization requires --confirm",
                ));
            }
            let drives = native_drives()?.drives()?;
            let drive = drives
                .iter()
                .find(|d| d.mount_root == mount)
                .ok_or_else(|| Error::new("drive_absent", "Mounted volume not found"))?;
            Ok(serde_json::to_value(app.initialize_vault(drive, &name)?)?)
        }
        Command::Sync {
            project_id,
            vault,
            confirm,
            dry_run,
            message,
        } => {
            if !dry_run && !confirm {
                return Err(Error::new(
                    "confirmation_required",
                    "Sync requires --confirm",
                ));
            }
            weka_core::valid_id(&project_id)?;
            weka_core::valid_id(&vault)?;
            let p = app.catalog.project(&project_id)?;
            if dry_run {
                let scan = if p.mode == ProjectMode::Git {
                    app.scan(&project_id)?
                } else {
                    app.scan_with_snapshots(&project_id, &snapshot_engine(&dir)?)?
                };
                let left_out = match p.mode {
                    ProjectMode::Git => Some(app.git.left_out(&p.path)?),
                    _ => None,
                };
                return Ok(
                    serde_json::json!({"dry_run":true,"mode":p.mode,"exclusions":p.exclusions,"message":message,"vault":app.catalog.vault(&vault)?,"scan":scan,"left_out":left_out}),
                );
            }
            Ok(serde_json::to_value(if p.mode == ProjectMode::Git {
                app.sync_named(&project_id, &vault, confirm, &message)?
            } else {
                app.sync_snapshot_named(
                    &project_id,
                    &vault,
                    &snapshot_engine(&dir)?,
                    confirm,
                    &message,
                )?
            })?)
        }
        Command::Restore {
            version_id,
            target,
            confirm,
        } => {
            if !confirm {
                return Err(Error::new(
                    "confirmation_required",
                    "Restore requires --confirm",
                ));
            }
            weka_core::valid_id(&version_id)?;
            if app.catalog.version(&version_id)?.mode == ProjectMode::Git {
                app.restore(&version_id, &target, confirm)?;
            } else {
                app.restore_with_snapshots(&version_id, &target, &snapshot_engine(&dir)?, confirm)?;
            }
            Ok(serde_json::json!({"restored":true,"target":target}))
        }
        Command::Drive { .. } => unreachable!(),
    }
}
/// Escapes characters that could hide or reorder text on the terminal. They only
/// occur inside JSON strings, so the output keeps the same meaning.
fn visible(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        let hidden = c.is_control() && c != '\n'
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
        if hidden {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        } else {
            out.push(c);
        }
    }
    out
}
fn main() {
    let args = Args::parse();
    let json = args.json;
    match run(args) {
        Ok(value) => println!(
            "{}",
            visible(&if json {
                value.to_string()
            } else {
                serde_json::to_string_pretty(&value).expect("JSON Value serializes")
            })
        ),
        Err(e) => {
            if json {
                println!("{}", serde_json::json!({"error":e}));
            } else {
                eprintln!("{e}");
            }
            std::process::exit(match e.code {
                "confirmation_required" | "unsafe_path" | "invalid_id" => 2,
                "drive_absent" | "drive_changed" | "vault_busy" => 3,
                _ => 1,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hidden_characters_are_shown_and_json_is_unchanged() {
        let value = serde_json::json!({"message": "ok \u{202e}\u{9b}2J\u{7f}\u{e0041} é 日本"});
        let shown = super::visible(&serde_json::to_string_pretty(&value).unwrap());
        assert!(shown.contains("\\u202e\\u009b2J\\u007f\\udb40\\udc41 é 日本"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&shown).unwrap(),
            value
        );
    }
}
