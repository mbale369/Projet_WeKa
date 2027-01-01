//! Kopia 0.23.1 filesystem adapter. No shell, password argv, prune or free-log parser.
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio::io::AsyncReadExt;
use weka_core::{
    Error, Project, Result, Secret, SecretStore, SnapshotArtifact, SnapshotEngine, SnapshotStats,
    SourceStamp, Vault, VaultSession, Version,
};

pub struct Kopia {
    binary: PathBuf,
    state: PathBuf,
    secrets: Arc<dyn SecretStore>,
    timeout: Duration,
}
/// Installed by the Linux package, see `scripts/build_deb.py`.
const PACKAGED_KOPIA: &str = "/usr/lib/weka/kopia";
/// Copying, checking or restoring the 2 GiB allowed per project at 512 KiB/s.
const TRANSFER: Duration = Duration::from_secs(120 + 4096);
impl Kopia {
    pub fn installed(state: PathBuf, secrets: Arc<dyn SecretStore>) -> Result<Self> {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return Err(Error::new(
                "unsupported_platform",
                "Only the Linux x86_64 Kopia artifact has been qualified; no cross-platform binary fallback",
            ));
        }
        if let Some(path) = std::env::var_os("WEKA_KOPIA_BINARY") {
            return Self::new(PathBuf::from(path), state, secrets);
        }
        let home = std::env::var_os("HOME")
            .ok_or_else(|| Error::new("kopia_missing", "HOME or explicit Kopia path required"))?;
        let personal = PathBuf::from(home)
            .join(".local/share/weka-tools/kopia/0.23.1/kopia-0.23.1-linux-x64/kopia");
        let packaged = PathBuf::from(PACKAGED_KOPIA);
        // Both are checked against the same pinned SHA-256 before any use.
        let binary = if !personal.exists() && packaged.exists() {
            packaged
        } else {
            personal
        };
        Self::new(binary, state, secrets)
    }
    pub fn new(binary: PathBuf, state: PathBuf, secrets: Arc<dyn SecretStore>) -> Result<Self> {
        let binary = weka_security::no_symlinks(&binary)?;
        let mut file = fs::File::open(&binary)?;
        let mut digest = Sha256::new();
        std::io::copy(&mut file, &mut digest)?;
        if format!("{:x}", digest.finalize())
            != "e306c3d48b47756912928738241baffe68d1a8a16ab804ab3fbabd725a61df7f"
        {
            return Err(Error::new(
                "kopia_identity",
                "Executable differs from the verified 0.23.1 build",
            ));
        }
        let state = weka_security::create_private_directories(&state)?;
        let value = Self {
            binary,
            state,
            secrets,
            timeout: Duration::from_secs(120),
        };
        let bytes = value.command(
            &value.state,
            &value.state.join("probe.config"),
            None,
            &["--version".into()],
        )?;
        if !String::from_utf8_lossy(&bytes).starts_with("0.23.1 build:") {
            return Err(Error::new(
                "kopia_version",
                "Only tested Kopia 0.23.1 is supported",
            ));
        }
        Ok(value)
    }
    fn command(
        &self,
        cwd: &Path,
        config: &Path,
        secret: Option<&Secret>,
        args: &[OsString],
    ) -> Result<Vec<u8>> {
        self.command_for(cwd, config, secret, args, self.timeout)
    }
    fn command_for(
        &self,
        cwd: &Path,
        config: &Path,
        secret: Option<&Secret>,
        args: &[OsString],
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        rt.block_on(async {
            let mut command = tokio::process::Command::new(&self.binary);
            command
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .env("HOME", &self.state)
                .env("XDG_CONFIG_HOME", &self.state)
                .env("XDG_CACHE_HOME", &self.state)
                .env("KOPIA_CHECK_FOR_UPDATES", "false")
                .env("GOMAXPROCS", "2")
                .current_dir(cwd)
                .args(["--config-file"])
                .arg(config)
                .args([
                    "--no-persist-credentials",
                    "--no-use-keyring",
                    "--no-auto-maintenance",
                    "--disable-file-logging",
                    "--disable-content-log",
                    "--no-progress",
                    "--log-level=error",
                ])
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            if let Some(secret) = secret {
                command.env("KOPIA_PASSWORD", secret.expose());
            }
            let mut child = command.spawn()?;
            let output = child
                .stdout
                .take()
                .ok_or_else(|| Error::new("kopia_io", "Missing output"))?;
            let errors = child
                .stderr
                .take()
                .ok_or_else(|| Error::new("kopia_io", "Missing error pipe"))?;
            let (status, bytes, _) = tokio::time::timeout(timeout, async {
                let stdout = async {
                    let mut bytes = Vec::new();
                    output
                        .take(16 * 1024 * 1024 + 1)
                        .read_to_end(&mut bytes)
                        .await?;
                    Ok::<_, std::io::Error>(bytes)
                };
                let stderr = async {
                    let mut bytes = Vec::new();
                    errors.take(64 * 1024).read_to_end(&mut bytes).await?;
                    Ok::<_, std::io::Error>(bytes)
                };
                tokio::try_join!(child.wait(), stdout, stderr)
            })
            .await
            .map_err(|_| {
                Error::new(
                    "kopia_timeout",
                    "Kopia exceeded its bounded deadline; reconcile before retry",
                )
            })??;
            if !status.success() {
                return Err(Error::new(
                    "kopia_failed",
                    "Kopia refused the operation; raw output and secrets not exposed",
                ));
            }
            if bytes.len() > 16 * 1024 * 1024 {
                return Err(Error::new(
                    "snapshot_limit",
                    "Kopia structured output too large",
                ));
            }
            Ok(bytes)
        })
    }
    fn context(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        initialize: Option<&Secret>,
    ) -> Result<(PathBuf, PathBuf, Secret)> {
        session.check()?;
        weka_core::valid_id(&vault.id)?;
        if self.state.starts_with(&vault.path) || vault.path.starts_with(&self.state) {
            return Err(Error::new(
                "unsafe_scope",
                "State and vault must not contain each other",
            ));
        }
        let vault_state = weka_security::create_private_directories(&self.state.join(&vault.id))?;
        let sessions = weka_security::create_private_directories(&vault_state.join("sessions"))?;
        if fs::read_dir(&sessions)?.count() >= 4096 {
            return Err(Error::new(
                "snapshot_limit",
                "Session metadata retention limit reached; explicit maintenance required",
            ));
        }
        let op = weka_security::create_private_directories(&sessions.join(weka_core::id()))?;
        let config = op.join("repository.config");
        let cache = weka_security::create_private_directories(&vault_state.join("cache"))?;
        let repo = session.child(Path::new("kopia"))?;
        let secret = if let Some(secret) = initialize {
            secret.clone()
        } else {
            self.secrets.get(&vault.id)?
        };
        // Kopia owns its on-disk format (including .f/sharding layouts).
        // A pre-existing path is connected/validated by Kopia, never recreated.
        let create = initialize.is_some() && !repo.exists();
        if let Some(value) = initialize.filter(|_| create) {
            self.secrets.put(&vault.id, value)?;
            let stored = self.secrets.get(&vault.id)?;
            if stored.expose() != value.expose() {
                return Err(Error::new(
                    "secret_changed",
                    "Stored secret verification failed",
                ));
            }
        }
        let mut args = vec![
            "repository".into(),
            if create {
                "create".into()
            } else {
                "connect".into()
            },
            "filesystem".into(),
            "--path".into(),
            repo.as_os_str().to_owned(),
            "--cache-directory".into(),
            cache.into_os_string(),
            "--no-check-for-updates".into(),
            "--no-enable-actions".into(),
            "--content-cache-size-limit-mb=4".into(),
            "--metadata-cache-size-limit-mb=4".into(),
        ];
        if initialize.is_none() {
            args.push("--readonly".into());
        }
        self.command(&op, &config, Some(&secret), &args)?;
        session.check()?;
        if let Some(value) = initialize.filter(|_| !create) {
            self.secrets.put(&vault.id, value)?;
        }
        Ok((op, config, secret))
    }
    fn writable_context(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
    ) -> Result<(PathBuf, PathBuf, Secret)> {
        if !session.child(Path::new("kopia"))?.is_dir() {
            return Err(Error::new(
                "snapshot_not_initialized",
                "Explicit repository setup required",
            ));
        }
        let secret = self.secrets.get(&vault.id)?;
        self.context(vault, session, Some(&secret))
    }
    fn artifact(value: &serde_json::Value) -> Result<SnapshotArtifact> {
        if value
            .get("incomplete")
            .is_some_and(|v| !v.is_null() && v != false && v != "")
        {
            return Err(Error::new(
                "snapshot_incomplete",
                "Incomplete snapshot is not a verified backup",
            ));
        }
        let snapshot_id = value["id"]
            .as_str()
            .ok_or_else(|| Error::new("kopia_parse", "Snapshot ID missing"))?
            .to_owned();
        let root_id = value["rootEntry"]["obj"]
            .as_str()
            .ok_or_else(|| Error::new("kopia_parse", "Snapshot root missing"))?
            .to_owned();
        valid_artifact(&SnapshotArtifact {
            snapshot_id: snapshot_id.clone(),
            root_id: root_id.clone(),
        })?;
        Ok(SnapshotArtifact {
            snapshot_id,
            root_id,
        })
    }
    fn tagged_snapshot(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        job: &str,
    ) -> Result<Option<serde_json::Value>> {
        weka_core::valid_id(job)?;
        let (op, config, secret) = self.context(vault, session, None)?;
        let bytes = self.command(
            &op,
            &config,
            Some(&secret),
            &[
                "snapshot".into(),
                "list".into(),
                "--all".into(),
                "--json".into(),
                "--tags".into(),
                format!("weka-job:{job}").into(),
            ],
        )?;
        session.check()?;
        let mut values: Vec<serde_json::Value> = serde_json::from_slice(&bytes)?;
        if values.len() > 1 {
            return Err(Error::new(
                "snapshot_ambiguous",
                "More than one snapshot for a durable job",
            ));
        }
        Ok(values.pop())
    }
}
impl SnapshotEngine for Kopia {
    fn recovery_size(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        job: &str,
        artifact: &SnapshotArtifact,
    ) -> Result<u64> {
        let value = self
            .tagged_snapshot(vault, session, job)?
            .ok_or_else(|| Error::new("recovery_metadata", "Snapshot tag missing"))?;
        let actual = Self::artifact(&value)?;
        if actual.snapshot_id != artifact.snapshot_id || actual.root_id != artifact.root_id {
            return Err(Error::new(
                "recovery_metadata",
                "Snapshot size query does not match artifact",
            ));
        }
        value["stats"]["totalSize"].as_u64().ok_or_else(|| {
            Error::new(
                "recovery_size_unavailable",
                "Structured snapshot logical size unavailable",
            )
        })
    }
    fn inspect_source(&self, project: &Project, hash: bool) -> Result<SourceStamp> {
        if self.state.starts_with(&project.path) || project.path.starts_with(&self.state) {
            return Err(Error::new(
                "unsafe_scope",
                "Application state and source must not contain each other",
            ));
        }
        weka_scanner::tree::inspect(project, hash)
    }
    fn initialize(&self, vault: &Vault, session: &dyn VaultSession, secret: &Secret) -> Result<()> {
        self.context(vault, session, Some(secret))?;
        Ok(())
    }
    fn probe(&self, vault: &Vault, session: &dyn VaultSession) -> Result<()> {
        let (op, config, secret) = self.context(vault, session, None)?;
        let bytes = self.command(
            &op,
            &config,
            Some(&secret),
            &["repository".into(), "status".into(), "--json".into()],
        )?;
        let _: serde_json::Value = serde_json::from_slice(&bytes)?;
        Ok(())
    }
    fn create(
        &self,
        project: &Project,
        vault: &Vault,
        session: &dyn VaultSession,
        version: &Version,
    ) -> Result<SnapshotArtifact> {
        let job = version
            .job_id
            .as_ref()
            .ok_or_else(|| Error::new("invalid_data", "Durable job ID required"))?;
        weka_core::valid_id(job)?;
        if let Some(found) = self.find(vault, session, job)? {
            return Ok(found);
        }
        let (op, config, secret) = self.writable_context(vault, session)?;
        let policy = vec![
            "policy".into(),
            "set".into(),
            project.path.as_os_str().to_owned(),
            "--clear-ignore".into(),
            "--clear-dot-ignore".into(),
            "--ignore-cache-dirs=false".into(),
            "--one-file-system=true".into(),
            "--ignore-file-errors=false".into(),
            "--ignore-dir-errors=false".into(),
            "--ignore-unknown-types=false".into(),
            "--max-parallel-file-reads=2".into(),
        ];
        self.command(&op, &config, Some(&secret), &policy)?;
        if !project.exclusions.is_empty() {
            let mut add = vec![
                "policy".into(),
                "set".into(),
                project.path.as_os_str().to_owned(),
            ];
            for path in &project.exclusions {
                add.push("--add-ignore".into());
                add.push(OsString::from(format!("/{}", path.to_string_lossy())));
            }
            self.command(&op, &config, Some(&secret), &add)?;
        }
        let policy_json = self.command(
            &op,
            &config,
            Some(&secret),
            &[
                "policy".into(),
                "show".into(),
                "--json".into(),
                project.path.as_os_str().to_owned(),
            ],
        )?;
        let _: serde_json::Value = serde_json::from_slice(&policy_json)?;
        fs::write(op.join("policy-validation.json"), policy_json)?;
        let bytes = self.command_for(
            &op,
            &config,
            Some(&secret),
            &[
                "snapshot".into(),
                "create".into(),
                project.path.as_os_str().to_owned(),
                "--json".into(),
                "--parallel=2".into(),
                "--force-hash=100".into(),
                "--no-send-snapshot-report".into(),
                "--pin=weka-keep-all".into(),
                "--tags".into(),
                format!("weka-job:{job}").into(),
            ],
            TRANSFER,
        )?;
        session.check()?;
        Self::artifact(&serde_json::from_slice(&bytes)?)
    }
    fn find(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        job_id: &str,
    ) -> Result<Option<SnapshotArtifact>> {
        self.tagged_snapshot(vault, session, job_id)?
            .as_ref()
            .map(Self::artifact)
            .transpose()
    }
    fn verify(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        artifact: &SnapshotArtifact,
    ) -> Result<()> {
        valid_artifact(artifact)?;
        let (op, config, secret) = self.context(vault, session, None)?;
        self.command_for(
            &op,
            &config,
            Some(&secret),
            &[
                "snapshot".into(),
                "verify".into(),
                "--verify-files-percent=100".into(),
                "--parallel=2".into(),
                "--file-parallelism=2".into(),
                artifact.snapshot_id.clone().into(),
            ],
            TRANSFER,
        )?;
        session.check()
    }
    fn restore_to(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        artifact: &SnapshotArtifact,
        target: &Path,
    ) -> Result<()> {
        valid_artifact(artifact)?;
        if target.symlink_metadata().is_ok() {
            return Err(Error::new("target_exists", "New destination required"));
        }
        weka_security::no_symlinks(
            target
                .parent()
                .ok_or_else(|| Error::new("unsafe_path", "Target parent required"))?,
        )?;
        let (op, config, secret) = self.context(vault, session, None)?;
        self.command_for(
            &op,
            &config,
            Some(&secret),
            &[
                "snapshot".into(),
                "restore".into(),
                artifact.root_id.clone().into(),
                target.as_os_str().to_owned(),
                "--parallel=2".into(),
                "--no-overwrite-files".into(),
                "--no-overwrite-directories".into(),
                "--no-overwrite-symlinks".into(),
            ],
            TRANSFER,
        )?;
        session.check()
    }
    fn stats(&self, _vault: &Vault, session: &dyn VaultSession) -> Result<SnapshotStats> {
        let root = session.child(Path::new("kopia"))?;
        let mut todo = vec![root];
        let mut total = 0u64;
        let mut count = 0;
        while let Some(path) = todo.pop() {
            let meta = path.symlink_metadata()?;
            if meta.file_type().is_symlink() {
                return Err(Error::new("symlink", "Repository symlink refused"));
            }
            if meta.is_dir() {
                for entry in fs::read_dir(path)? {
                    todo.push(entry?.path());
                }
            } else if meta.is_file() {
                total += meta.len();
            }
            count += 1;
            if count > 100_000 {
                return Err(Error::new(
                    "snapshot_limit",
                    "Repository metadata limit reached",
                ));
            }
        }
        session.check()?;
        Ok(SnapshotStats {
            physical_bytes: total,
            logical_bytes: None,
        })
    }
}
fn valid_artifact(value: &SnapshotArtifact) -> Result<()> {
    if !(32..=64).contains(&value.snapshot_id.len())
        || !value.snapshot_id.bytes().all(|b| b.is_ascii_hexdigit())
        || !value.root_id.starts_with('k')
        || !(33..=129).contains(&value.root_id.len())
        || !value.root_id[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::new(
            "kopia_parse",
            "Unsupported snapshot/object identifier",
        ));
    }
    Ok(())
}
