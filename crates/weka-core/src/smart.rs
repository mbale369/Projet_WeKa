//! Snapshot contracts. Secret values are opaque and never serializable.
use crate::{Error, Project, Result, Vault, VaultSession, Version};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    fmt,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

#[derive(Clone)]
pub struct Secret(Zeroizing<String>);
impl Secret {
    pub fn new(value: String) -> Result<Self> {
        if !(12..=1024).contains(&value.len()) || value.contains('\0') {
            return Err(Error::new(
                "invalid_secret",
                "Secret requires 12..1024 bytes without NUL",
            ));
        }
        Ok(Self(Zeroizing::new(value)))
    }
    pub fn expose(&self) -> &str {
        self.0.as_str()
    }
}
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}
impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Self::new(String::deserialize(d)?)
            .map_err(|_| serde::de::Error::custom("Invalid secret size/encoding"))
    }
}
pub trait SecretStore: Send + Sync {
    fn put(&self, vault: &str, secret: &Secret) -> Result<()>;
    fn get(&self, vault: &str) -> Result<Secret>;
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceEntry {
    pub path: PathBuf,
    pub size: u64,
    pub modified_ns: u128,
    pub permissions: u32,
    #[serde(default)]
    pub directory: bool,
    #[serde(default)]
    pub hash: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceStamp {
    #[serde(default)]
    pub entries: Vec<SourceEntry>,
    pub bytes: u64,
    pub metadata_digest: String,
    #[serde(default)]
    pub content_digest: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotArtifact {
    pub snapshot_id: String,
    pub root_id: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotStats {
    pub physical_bytes: u64,
    pub logical_bytes: Option<u64>,
}
pub trait SnapshotEngine: Send + Sync {
    fn recovery_size(
        &self,
        _vault: &Vault,
        _session: &dyn VaultSession,
        _job: &str,
        _artifact: &SnapshotArtifact,
    ) -> Result<u64> {
        Err(Error::new(
            "recovery_size_unavailable",
            "Structured artifact size is required before recovery restoration",
        ))
    }
    fn inspect_source(&self, project: &Project, hash: bool) -> Result<SourceStamp>;
    fn initialize(&self, vault: &Vault, session: &dyn VaultSession, secret: &Secret) -> Result<()>;
    fn probe(&self, vault: &Vault, session: &dyn VaultSession) -> Result<()>;
    fn create(
        &self,
        project: &Project,
        vault: &Vault,
        session: &dyn VaultSession,
        version: &Version,
    ) -> Result<SnapshotArtifact>;
    fn find(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        job_id: &str,
    ) -> Result<Option<SnapshotArtifact>>;
    fn verify(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        artifact: &SnapshotArtifact,
    ) -> Result<()>;
    fn restore_to(
        &self,
        vault: &Vault,
        session: &dyn VaultSession,
        artifact: &SnapshotArtifact,
        target: &Path,
    ) -> Result<()>;
    fn stats(&self, vault: &Vault, session: &dyn VaultSession) -> Result<SnapshotStats>;
}
pub fn validate_exclusions(paths: &[PathBuf]) -> Result<()> {
    if paths.len() > 64 {
        return Err(Error::new("scan_limit", "At most 64 exclusions"));
    }
    for path in paths {
        if path.as_os_str().is_empty()
            || path
                .components()
                .any(|p| !matches!(p, std::path::Component::Normal(_)))
            || path
                .to_string_lossy()
                .contains(['*', '?', '[', ']', '\n', '\r'])
        {
            return Err(Error::new(
                "unsafe_exclusion",
                "Exclusions must be literal relative paths without wildcards",
            ));
        }
    }
    Ok(())
}

use crate::{
    Catalog, Change, GitEngine, Job, JobState, ProjectMode, Scan, Scanner, Service, Storage,
};
use std::collections::BTreeMap;
impl<C: Catalog, G: GitEngine, S: Scanner, V: Storage> Service<C, G, S, V> {
    pub fn register_mode(
        &mut self,
        name: String,
        path: PathBuf,
        mode: ProjectMode,
        mut exclusions: Vec<PathBuf>,
        engine: &dyn SnapshotEngine,
        approved: bool,
    ) -> Result<Project> {
        if mode == ProjectMode::Git {
            if !exclusions.is_empty() {
                return Err(Error::new(
                    "unsafe_exclusion",
                    "Git exclusions are controlled by Git, not Snapshot policy",
                ));
            }
            return self.register(name, path);
        }
        if !approved {
            return Err(Error::new(
                "confirmation_required",
                "Smart Storage registration/format requires confirmation",
            ));
        }
        if name.trim().is_empty() || name.len() > 200 {
            return Err(Error::new("invalid_name", "Name requires 1..200 bytes"));
        }
        if mode == ProjectMode::Hybrid && !exclusions.iter().any(|p| p == Path::new(".git")) {
            exclusions.push(".git".into());
        }
        validate_exclusions(&exclusions)?;
        let mut project = Project {
            id: crate::id(),
            name,
            path,
            mode,
            archived: false,
            exclusions,
        };
        engine.inspect_source(&project, false)?;
        if mode == ProjectMode::Hybrid {
            self.git.inspect(&project.path)?;
        }
        project.path = project.path.canonicalize()?;
        self.catalog.ensure_smart_schema(true)?;
        for existing in self.catalog.all_projects()? {
            if existing.path == project.path && existing.archived {
                project.id = existing.id;
                self.catalog.update_project(&project)?;
                return Ok(project);
            }
        }
        self.catalog.add_project(&project)?;
        Ok(project)
    }
    pub fn scan_with_snapshots(&self, id: &str, engine: &dyn SnapshotEngine) -> Result<Scan> {
        crate::valid_id(id)?;
        let p = self.catalog.project(id)?;
        if p.mode == ProjectMode::Git {
            return self.scan(id);
        }
        if p.archived {
            return Err(Error::new("archived", "Project archived"));
        }
        let now = engine.inspect_source(&p, false)?;
        let summaries = self.catalog.versions(id)?;
        let old = summaries
            .first()
            .map(|v| self.catalog.version(&v.id))
            .transpose()?;
        if old.as_ref().is_some_and(|v| v.recovered) {
            return Err(Error::new(
                "source_index_unavailable",
                "Recovered snapshot has no original source index; restore or explicitly create a new baseline",
            ));
        }
        let previous = old.as_ref().and_then(|v| v.source_stamp.as_ref());
        let old_entries = previous
            .map(|s| {
                s.entries
                    .iter()
                    .map(|e| (e.path.clone(), e))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        let current = now
            .entries
            .iter()
            .map(|e| (e.path.clone(), e))
            .collect::<BTreeMap<_, _>>();
        let mut changes = Vec::new();
        for entry in &now.entries {
            let kind = match old_entries.get(&entry.path) {
                None => Some("added"),
                Some(old)
                    if old.size != entry.size
                        || old.modified_ns != entry.modified_ns
                        || old.permissions != entry.permissions
                        || old.directory != entry.directory =>
                {
                    Some("modified")
                }
                _ => None,
            };
            if let Some(kind) = kind {
                changes.push(Change {
                    kind: kind.into(),
                    path: entry.path.clone(),
                    previous_path: None,
                    size: Some(entry.size),
                });
            }
        }
        for path in old_entries.keys() {
            if !current.contains_key(path) {
                changes.push(Change {
                    kind: "deleted".into(),
                    path: path.clone(),
                    previous_path: None,
                    size: None,
                });
            }
        }
        if p.mode == ProjectMode::Hybrid {
            let git = self.git.inspect(&p.path)?;
            Ok(Scan {
                head: format!("{}:{}", git.head, now.metadata_digest),
                branch: git.branch,
                changes,
            })
        } else {
            Ok(Scan {
                head: now.metadata_digest,
                branch: None,
                changes,
            })
        }
    }
    pub fn initialize_snapshots(
        &mut self,
        vault: &str,
        engine: &dyn SnapshotEngine,
        secret: &Secret,
        approved: bool,
        recovery_ack: bool,
    ) -> Result<()> {
        if !approved || !recovery_ack {
            return Err(Error::new(
                "confirmation_required",
                "Confirm setup and independent recovery-secret retention",
            ));
        }
        crate::valid_id(vault)?;
        let v = self.catalog.vault(vault)?;
        let guard = self.storage.acquire(&v)?;
        self.catalog.ensure_smart_schema(true)?;
        engine.initialize(&v, guard.as_ref(), secret)
    }
    pub fn sync_with_snapshots(
        &mut self,
        id: &str,
        vault: &str,
        engine: &dyn SnapshotEngine,
        approved: bool,
    ) -> Result<Job> {
        self.sync_snapshot_named(id, vault, engine, approved, "")
    }
    pub fn sync_snapshot_named(
        &mut self,
        id: &str,
        vault: &str,
        engine: &dyn SnapshotEngine,
        approved: bool,
        message: &str,
    ) -> Result<Job> {
        self.sync_snapshot_named_checked(id, vault, engine, approved, message, None)
    }
    pub fn sync_snapshot_named_checked(
        &mut self,
        id: &str,
        vault: &str,
        engine: &dyn SnapshotEngine,
        approved: bool,
        message: &str,
        expected: Option<&str>,
    ) -> Result<Job> {
        if message.len() > 1024 {
            return Err(Error::new(
                "invalid_message",
                "Version message exceeds 1024 bytes",
            ));
        }
        if !approved {
            return Err(Error::new(
                "confirmation_required",
                "Confirmed snapshot plan required",
            ));
        }
        crate::valid_id(id)?;
        crate::valid_id(vault)?;
        let p = self.catalog.project(id)?;
        if p.mode == ProjectMode::Git {
            return self.sync_named_checked(id, vault, approved, message, expected);
        }
        if p.archived {
            return Err(Error::new("archived", "Project archived"));
        }
        self.catalog.ensure_smart_schema(false)?;
        let v = self.catalog.vault(vault)?;
        safe_pair(&p, &v)?;
        let before = engine.inspect_source(&p, true)?;
        let git = if p.mode == ProjectMode::Hybrid {
            Some(self.git.inspect(&p.path)?)
        } else {
            None
        };
        if let Some(expected) = expected {
            let head = git
                .as_ref()
                .map(|scan| format!("{}:{}", scan.head, before.metadata_digest))
                .unwrap_or_else(|| before.metadata_digest.clone());
            if crate::source_fingerprint(&p, &head, before.content_digest.as_deref())? != expected {
                return Err(Error::new(
                    "source_changed",
                    "Source differs from approved plan at core capture",
                ));
            }
        }
        for job in self.catalog.jobs()? {
            if job.version.project_id == p.id
                && job.version.vault_id == v.id
                && !job.state.is_verified()
                && job.version.mode == p.mode
                && job.version.source_stamp.as_ref().is_some_and(|s| {
                    s.content_digest == before.content_digest
                        && s.metadata_digest == before.metadata_digest
                })
            {
                return Err(Error::new(
                    "partial_job_pending",
                    "Matching partial job exists; use explicit resume",
                ));
            }
        }
        let version_id = crate::id();
        let job_id = crate::id();
        let job = Job {
            id: job_id.clone(),
            state: JobState::Planned,
            error_code: None,
            version: Version {
                recovered: false,
                schema: 2,
                id: version_id.clone(),
                project_id: p.id.clone(),
                vault_id: v.id,
                git_commit_id: git.as_ref().map(|g| g.head.clone()).unwrap_or_default(),
                git_ref: if git.is_some() {
                    format!("refs/heads/weka/{version_id}")
                } else {
                    String::new()
                },
                created_at_ms: crate::now_ms()?,
                state: JobState::Planned,
                mode: p.mode,
                kopia_snapshot_id: None,
                kopia_root_id: None,
                source_stamp: Some(before),
                exclusions: p.exclusions.clone(),
                job_id: Some(job_id),
                message: message.into(),
            },
        };
        self.catalog.save_job(&job)?;
        self.execute_smart(job, engine)
    }
    pub fn resume_snapshot_job(
        &mut self,
        id: &str,
        engine: &dyn SnapshotEngine,
        approved: bool,
    ) -> Result<Job> {
        if !approved {
            return Err(Error::new(
                "confirmation_required",
                "Resume requires explicit confirmation",
            ));
        }
        crate::valid_id(id)?;
        let job = self.catalog.job(id)?;
        if job.version.mode == ProjectMode::Git {
            return Err(Error::new(
                "unsupported",
                "This resume path is for Snapshot/Hybrid jobs",
            ));
        }
        if job.state.is_verified() {
            return Ok(job);
        }
        self.execute_smart(job, engine)
    }
    fn execute_smart(&mut self, mut job: Job, engine: &dyn SnapshotEngine) -> Result<Job> {
        let mut p = self.catalog.project(&job.version.project_id)?;
        if p.archived {
            return Err(Error::new("archived", "Project archived"));
        }
        p.mode = job.version.mode;
        p.exclusions = job.version.exclusions.clone();
        let v = self.catalog.vault(&job.version.vault_id)?;
        safe_pair(&p, &v)?;
        let guard = self.storage.acquire(&v)?;
        let before = job
            .version
            .source_stamp
            .clone()
            .ok_or_else(|| Error::new("invalid_data", "Source index missing"))?;
        let current = engine.inspect_source(&p, true)?;
        if current.content_digest != before.content_digest
            || current.metadata_digest != before.metadata_digest
        {
            return Err(Error::new(
                "source_changed",
                "Source no longer matches durable job; old artifacts retained",
            ));
        }
        job.state = JobState::Running;
        job.version.state = JobState::Running;
        job.error_code = None;
        self.catalog.save_job(&job)?;
        let result = (|| {
            guard.check()?;
            engine.probe(&v, guard.as_ref())?;
            if p.mode == ProjectMode::Hybrid {
                if self.git.inspect(&p.path)?.head != job.version.git_commit_id {
                    return Err(Error::new("source_changed", "Hybrid commit changed"));
                }
                let bare = guard.child(&PathBuf::from("git").join(format!("{}.git", p.id)))?;
                self.git.backup(&p.path, &bare, &job.version)?;
                guard.check()?;
                self.git.verify(&bare, &job.version)?;
                self.catalog.save_job(&job)?;
            }
            let artifact = if let (Some(snapshot_id), Some(root_id)) =
                (&job.version.kopia_snapshot_id, &job.version.kopia_root_id)
            {
                SnapshotArtifact {
                    snapshot_id: snapshot_id.clone(),
                    root_id: root_id.clone(),
                }
            } else {
                let a = engine.create(&p, &v, guard.as_ref(), &job.version)?;
                job.version.kopia_snapshot_id = Some(a.snapshot_id.clone());
                job.version.kopia_root_id = Some(a.root_id.clone());
                self.catalog.save_job(&job)?;
                a
            };
            guard.check()?;
            engine.verify(&v, guard.as_ref(), &artifact)?;
            let after = engine.inspect_source(&p, true)?;
            if after.content_digest != before.content_digest
                || after.metadata_digest != before.metadata_digest
            {
                return Err(Error::new(
                    "source_changed",
                    "Source changed during snapshot",
                ));
            }
            if p.mode == ProjectMode::Hybrid
                && self.git.inspect(&p.path)?.head != job.version.git_commit_id
            {
                return Err(Error::new(
                    "source_changed",
                    "Hybrid HEAD changed during snapshot",
                ));
            }
            job.version.state = JobState::Verified;
            guard.publish(&job.version)?;
            guard.check()?;
            job.state = JobState::Verified;
            self.catalog.finish(&job)
        })();
        if let Err(error) = result {
            job.state = JobState::Partial;
            job.version.state = JobState::Partial;
            job.error_code = Some(error.code.into());
            self.catalog.save_job(&job)?;
            return Err(error);
        }
        Ok(job)
    }
    pub fn restore_with_snapshots(
        &self,
        id: &str,
        target: &Path,
        engine: &dyn SnapshotEngine,
        approved: bool,
    ) -> Result<()> {
        if !approved {
            return Err(Error::new(
                "confirmation_required",
                "Restore requires confirmation",
            ));
        }
        crate::valid_id(id)?;
        let version = self.catalog.version(id)?;
        if version.mode == ProjectMode::Git {
            return self.restore(id, target, approved);
        }
        if !version.state.is_verified() || version.schema != 2 {
            return Err(Error::new(
                "unverified",
                "Verified supported version required",
            ));
        }
        if target.symlink_metadata().is_ok() {
            return Err(Error::new("target_exists", "New target required"));
        }
        for p in self.catalog.all_projects()? {
            if target.starts_with(&p.path) {
                return Err(Error::new(
                    "unsafe_scope",
                    "Restore cannot be within a source",
                ));
            }
        }
        for v in self.catalog.vaults()? {
            if target.starts_with(&v.path) {
                return Err(Error::new(
                    "unsafe_scope",
                    "Restore cannot be within a vault",
                ));
            }
        }
        let vault = self.catalog.vault(&version.vault_id)?;
        let guard = self.storage.acquire(&vault)?;
        let artifact = SnapshotArtifact {
            snapshot_id: version
                .kopia_snapshot_id
                .clone()
                .ok_or_else(|| Error::new("invalid_data", "Snapshot missing"))?,
            root_id: version
                .kopia_root_id
                .clone()
                .ok_or_else(|| Error::new("invalid_data", "Root missing"))?,
        };
        engine.verify(&vault, guard.as_ref(), &artifact)?;
        engine.restore_to(&vault, guard.as_ref(), &artifact, target)?;
        let project = Project {
            id: version.project_id.clone(),
            name: String::new(),
            path: target.to_owned(),
            mode: version.mode,
            archived: false,
            exclusions: version.exclusions.clone(),
        };
        let actual = engine.inspect_source(&project, true)?;
        if actual.content_digest
            != version
                .source_stamp
                .as_ref()
                .and_then(|s| s.content_digest.clone())
        {
            return Err(Error::new(
                "integrity",
                "Restored content differs from original index",
            ));
        }
        if version.mode == ProjectMode::Hybrid {
            let bare =
                guard.child(&PathBuf::from("git").join(format!("{}.git", version.project_id)))?;
            self.git.verify(&bare, &version)?;
            self.git.restore_metadata(&bare, &version, target)?;
        }
        guard.check()
    }
}
fn safe_pair(project: &Project, vault: &Vault) -> Result<()> {
    if project.path.starts_with(&vault.path) || vault.path.starts_with(&project.path) {
        return Err(Error::new(
            "unsafe_scope",
            "Source and vault cannot contain each other",
        ));
    }
    Ok(())
}
