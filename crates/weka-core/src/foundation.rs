use crate::{JobState, ProjectMode};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Serialize)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
}
impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::new(
            "io",
            format!("Filesystem operation failed ({:?})", e.kind()),
        )
    }
}
impl From<serde_json::Error> for Error {
    fn from(_: serde_json::Error) -> Self {
        Self::new("invalid_data", "Invalid structured metadata")
    }
}
pub type Result<T> = std::result::Result<T, Error>;
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn valid_id(value: &str) -> Result<()> {
    if uuid::Uuid::parse_str(value).is_ok_and(|v| v.to_string() == value) {
        Ok(())
    } else {
        Err(Error::new("invalid_id", "Expected canonical UUID"))
    }
}
pub fn now_ms() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::new("clock", "Clock before UNIX epoch"))?
        .as_millis() as u64)
}
/// A plan binds configuration and the exact source identity captured by the core.
pub fn source_fingerprint(project: &Project, head: &str, content: Option<&str>) -> Result<String> {
    if project.mode != ProjectMode::Git && content.is_none() {
        return Err(Error::new(
            "invalid_data",
            "Hashed source fingerprint required",
        ));
    }
    Ok(serde_json::to_string(&(
        head,
        &project.path,
        project.mode,
        &project.exclusions,
        content,
    ))?)
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub mode: ProjectMode,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub exclusions: Vec<PathBuf>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Drive {
    pub volume_id: String,
    pub mount_root: PathBuf,
    pub device_id: u64,
    pub filesystem: String,
    pub read_only: bool,
    pub external: bool,
}
impl Drive {
    /// Durable identity across replugs. The kernel may assign another device
    /// number to the same volume, so it only identifies the current mount.
    pub fn is_same_volume(&self, other: &Self) -> bool {
        let Self {
            volume_id,
            mount_root,
            device_id: _,
            filesystem,
            read_only,
            external,
        } = self;
        *volume_id == other.volume_id
            && *mount_root == other.mount_root
            && *filesystem == other.filesystem
            && *read_only == other.read_only
            && *external == other.external
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vault {
    pub schema: u32,
    pub id: String,
    pub path: PathBuf,
    pub drive: Drive,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Change {
    pub kind: String,
    pub path: PathBuf,
    pub previous_path: Option<PathBuf>,
    pub size: Option<u64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scan {
    pub head: String,
    pub branch: Option<String>,
    pub changes: Vec<Change>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Version {
    /// Imported from validated manifests; source-index completeness is not implied.
    #[serde(default, skip_serializing_if = "is_false")]
    pub recovered: bool,
    pub schema: u32,
    pub id: String,
    pub project_id: String,
    pub vault_id: String,
    pub git_commit_id: String,
    pub git_ref: String,
    pub created_at_ms: u64,
    pub state: JobState,
    #[serde(default)]
    pub mode: ProjectMode,
    #[serde(default)]
    pub kopia_snapshot_id: Option<String>,
    #[serde(default)]
    pub kopia_root_id: Option<String>,
    #[serde(default)]
    pub source_stamp: Option<crate::SourceStamp>,
    #[serde(default)]
    pub exclusions: Vec<PathBuf>,
    #[serde(default)]
    pub job_id: Option<String>,
    #[serde(default)]
    pub message: String,
}
fn is_false(value: &bool) -> bool {
    !*value
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub version: Version,
    pub state: JobState,
    pub error_code: Option<String>,
}

pub trait Catalog {
    fn add_project(&mut self, p: &Project) -> Result<()>;
    fn projects(&self) -> Result<Vec<Project>>;
    fn project(&self, id: &str) -> Result<Project>;
    fn all_projects(&self) -> Result<Vec<Project>>;
    fn update_project(&mut self, p: &Project) -> Result<()>;
    fn vaults(&self) -> Result<Vec<Vault>>;
    fn add_vault(&mut self, v: &Vault) -> Result<()>;
    fn vault(&self, id: &str) -> Result<Vault>;
    fn jobs(&self) -> Result<Vec<Job>>;
    fn job(&self, id: &str) -> Result<Job>;
    fn save_job(&mut self, j: &Job) -> Result<()>;
    fn finish(&mut self, j: &Job) -> Result<()>;
    fn versions(&self, project: &str) -> Result<Vec<Version>>;
    fn version(&self, id: &str) -> Result<Version>;
    fn ensure_smart_schema(&mut self, approved: bool) -> Result<()>;
}
pub trait GitEngine {
    fn inspect(&self, source: &Path) -> Result<Scan>;
    fn backup(&self, source: &Path, bare: &Path, version: &Version) -> Result<()>;
    fn verify(&self, bare: &Path, version: &Version) -> Result<()>;
    fn restore(&self, bare: &Path, version: &Version, target: &Path) -> Result<()>;
    fn tracked_files(&self, _source: &Path) -> Result<Vec<PathBuf>> {
        Err(Error::new("unsupported", "File listing not available"))
    }
    fn compare(&self, _source: &Path, _base: Option<&str>, _head: &str) -> Result<Vec<Change>> {
        Err(Error::new("unsupported", "Commit comparison not available"))
    }
    fn diff_text(&self, _source: &Path, _path: &Path, _base: Option<&str>) -> Result<String> {
        Err(Error::new("unsupported", "Text diff not available"))
    }
    fn restore_metadata(&self, _bare: &Path, _version: &Version, _target: &Path) -> Result<()> {
        Err(Error::new(
            "unsupported",
            "Git metadata restoration unavailable",
        ))
    }
}
pub trait Scanner {
    fn scan(&self, root: &Path, status: Scan) -> Result<Scan>;
}
pub trait DriveProvider {
    fn drives(&self) -> Result<Vec<Drive>>;
    fn available_space(&self, root: &Path) -> Result<u64>;
}
pub trait VaultSession {
    /// Pinned directory handle on Linux, not a fall-back mount path.
    fn root(&self) -> &Path;
    fn child(&self, relative: &Path) -> Result<PathBuf>;
    fn check(&self) -> Result<()>;
    fn publish(&self, version: &Version) -> Result<()>;
}
pub trait Storage {
    fn initialize(&self, drive: &Drive, name: &str) -> Result<Vault>;
    fn acquire<'a>(&'a self, vault: &Vault) -> Result<Box<dyn VaultSession + 'a>>;
}

pub struct Service<C, G, S, V> {
    pub catalog: C,
    pub git: G,
    pub scanner: S,
    pub storage: V,
}
impl<C: Catalog, G: GitEngine, S: Scanner, V: Storage> Service<C, G, S, V> {
    pub fn register(&mut self, name: String, path: PathBuf) -> Result<Project> {
        if name.trim().is_empty() || name.len() > 200 {
            return Err(Error::new("invalid_name", "Name must be 1..200 bytes"));
        }
        self.git.inspect(&path)?;
        let path = path.canonicalize()?;
        for mut existing in self.catalog.all_projects()? {
            if existing.path == path && existing.archived {
                existing.archived = false;
                existing.name = name;
                self.catalog.update_project(&existing)?;
                return Ok(existing);
            }
        }
        let project = Project {
            id: id(),
            name,
            path,
            mode: ProjectMode::Git,
            archived: false,
            exclusions: Vec::new(),
        };
        self.catalog.add_project(&project)?;
        Ok(project)
    }
    pub fn scan(&self, project: &str) -> Result<Scan> {
        valid_id(project)?;
        let p = self.catalog.project(project)?;
        if p.archived {
            return Err(Error::new("archived", "Project is archived"));
        }
        self.scanner.scan(&p.path, self.git.inspect(&p.path)?)
    }
    pub fn initialize_vault(&mut self, drive: &Drive, name: &str) -> Result<Vault> {
        if self.catalog.vaults()?.len() >= 1000 {
            return Err(Error::new("catalog_limit", "Vault catalogue limit reached"));
        }
        let vault = self.storage.initialize(drive, name)?;
        self.catalog.add_vault(&vault)?;
        Ok(vault)
    }
    /// Explicit sync backs up the existing HEAD only. Never stages or commits.
    pub fn sync(&mut self, project: &str, vault: &str, approved: bool) -> Result<Job> {
        self.sync_named(project, vault, approved, "")
    }
    pub fn sync_named(
        &mut self,
        project: &str,
        vault: &str,
        approved: bool,
        message: &str,
    ) -> Result<Job> {
        self.sync_named_checked(project, vault, approved, message, None)
    }
    pub fn sync_named_checked(
        &mut self,
        project: &str,
        vault: &str,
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
                "Explicit confirmation required",
            ));
        }
        valid_id(project)?;
        valid_id(vault)?;
        let p = self.catalog.project(project)?;
        if p.mode != ProjectMode::Git {
            return Err(Error::new("unsupported", "Only Git mode in Foundation"));
        }
        if p.archived {
            return Err(Error::new("archived", "Project is archived"));
        }
        let v = self.catalog.vault(vault)?;
        if p.path.starts_with(&v.path) || v.path.starts_with(&p.path) {
            return Err(Error::new(
                "unsafe_scope",
                "Project and vault must not contain each other",
            ));
        }
        let guard = self.storage.acquire(&v)?;
        let scan = self.git.inspect(&p.path)?;
        if let Some(expected) = expected
            && source_fingerprint(&p, &scan.head, None)? != expected
        {
            return Err(Error::new(
                "source_changed",
                "Source differs from approved plan at core capture",
            ));
        }
        if !scan.changes.is_empty() {
            return Err(Error::new(
                "uncommitted_changes",
                "Commit or explicitly resolve changed/untracked files with Git first; WeKa never stages them",
            ));
        }
        // Repeating a verified commit is an idempotent no-op, after verifying storage.
        let bare = guard.child(&PathBuf::from("git").join(format!("{}.git", p.id)))?;
        for old in self.catalog.versions(project)? {
            if old.vault_id == v.id && old.git_commit_id == scan.head && old.state.is_verified() {
                guard.check()?;
                self.git.verify(&bare, &old)?;
                return self
                    .catalog
                    .jobs()?
                    .into_iter()
                    .find(|job| job.version.id == old.id && job.state.is_verified())
                    .ok_or_else(|| {
                        Error::new(
                            "journal_missing",
                            "Verified version has no matching journal job",
                        )
                    });
            }
        }
        let version_id = id();
        let mut job = Job {
            id: id(),
            version: Version {
                recovered: false,
                schema: 1,
                id: version_id.clone(),
                project_id: p.id.clone(),
                vault_id: v.id,
                git_commit_id: scan.head,
                git_ref: format!("refs/heads/weka/{version_id}"),
                created_at_ms: now_ms()?,
                state: JobState::Planned,
                mode: ProjectMode::Git,
                kopia_snapshot_id: None,
                kopia_root_id: None,
                source_stamp: None,
                exclusions: Vec::new(),
                job_id: None,
                message: message.into(),
            },
            state: JobState::Planned,
            error_code: None,
        };
        self.catalog.save_job(&job)?;
        job.state = JobState::Running;
        job.version.state = JobState::Running;
        self.catalog.save_job(&job)?;
        let result = (|| {
            guard.check()?;
            self.git.backup(&p.path, &bare, &job.version)?;
            guard.check()?;
            self.git.verify(&bare, &job.version)?;
            // Workspace HEAD must not change between inspection and publication.
            let after = self.git.inspect(&p.path)?;
            if after.head != job.version.git_commit_id || !after.changes.is_empty() {
                return Err(Error::new(
                    "source_changed",
                    "HEAD or working files changed during backup",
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
            // A journal-write failure must not be hidden behind the original error.
            self.catalog.save_job(&job)?;
            return Err(error);
        }
        Ok(job)
    }
    pub fn restore(&self, version: &str, target: &Path, approved: bool) -> Result<()> {
        if !approved {
            return Err(Error::new(
                "confirmation_required",
                "Explicit confirmation required",
            ));
        }
        valid_id(version)?;
        if target.exists() || target.symlink_metadata().is_ok() {
            return Err(Error::new("target_exists", "Restore target must not exist"));
        }
        let version = self.catalog.version(version)?;
        if !version.state.is_verified() {
            return Err(Error::new("unverified", "Version not verified"));
        }
        let vault = self.catalog.vault(&version.vault_id)?;
        for project in self.catalog.all_projects()? {
            if target.starts_with(&project.path) {
                return Err(Error::new(
                    "unsafe_path",
                    "Restore must not be inside a registered source project",
                ));
            }
        }
        if target.starts_with(&vault.path) {
            return Err(Error::new(
                "unsafe_path",
                "Restore must not be inside the vault",
            ));
        }
        let guard = self.storage.acquire(&vault)?;
        let bare =
            guard.child(&PathBuf::from("git").join(format!("{}.git", version.project_id)))?;
        guard.check()?;
        self.git.verify(&bare, &version)?;
        self.git.restore(&bare, &version, target)?;
        guard.check()
    }
}
