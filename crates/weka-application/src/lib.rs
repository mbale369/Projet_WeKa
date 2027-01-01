//! Shared application boundary for Desktop, CLI and MCP; no GUI dependency.
mod coordination;
mod recovery;
pub use coordination::{AgentScope, DurablePlanView};
pub use recovery::RecoveryBinding;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use weka_core::{
    Catalog, Drive, DriveProvider, Error, GitEngine, ProjectMode, Result, Scan, Secret, Service,
    SnapshotEngine, Storage,
};
use weka_database::Database;
use weka_git::Git;
use weka_scanner::MetadataScanner;
use weka_storage::{
    VaultStorage, native_drives,
    signature::{self, DiskKey, SignatureState},
};

#[derive(Clone)]
pub struct Provider(pub Arc<dyn DriveProvider + Send + Sync>);
impl DriveProvider for Provider {
    fn drives(&self) -> Result<Vec<Drive>> {
        self.0.drives()
    }
    fn available_space(&self, path: &Path) -> Result<u64> {
        self.0.available_space(path)
    }
}
type App = Service<Database, Git, MetadataScanner, VaultStorage<Provider>>;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    pub language: String,
    pub theme: String,
    pub compact: bool,
}
impl Preferences {
    fn validate(&self) -> Result<()> {
        if !["auto", "fr", "en"].contains(&self.language.as_str())
            || !["auto", "dark", "light"].contains(&self.theme.as_str())
        {
            return Err(Error::new("invalid_data", "Unsupported preference"));
        }
        Ok(())
    }
}
/// Interface language for a POSIX locale such as `fr_CD.UTF-8`; English is the fallback.
fn interface_language(locale: &str) -> &'static str {
    match locale.split(['_', '.', '@', '-']).next() {
        Some(code) if code.eq_ignore_ascii_case("fr") => "fr",
        _ => "en",
    }
}
/// Language of the user's session; `None` lets the window ask the web view instead.
fn system_language() -> Option<&'static str> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .map(|locale| interface_language(&locale))
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Sync {
        projects: Vec<String>,
        vault_id: String,
        #[serde(default)]
        message: String,
    },
    Initialize {
        mount: PathBuf,
        name: String,
    },
    Restore {
        version_id: String,
        target: PathBuf,
    },
    Archive {
        project_id: String,
    },
    Register {
        name: String,
        path: PathBuf,
        mode: ProjectMode,
        exclusions: Vec<PathBuf>,
    },
    SetupSnapshots {
        vault_id: String,
    },
    Policy {
        project_id: String,
        exclusions: Vec<PathBuf>,
    },
    Resume {
        job_id: String,
    },
    Verify {
        version_id: String,
    },
    /// Turn an ordinary folder into a local repository with a first version.
    CreateRepo {
        name: String,
        path: PathBuf,
        message: String,
    },
    /// Record the pending changes, then copy them to the disk when one is given.
    Commit {
        project_id: String,
        message: String,
        #[serde(default)]
        vault_id: Option<String>,
    },
    Sign {
        vault_id: String,
    },
}
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Snapshot,
    AddProject {
        name: String,
        path: PathBuf,
    },
    Rename {
        project_id: String,
        name: String,
    },
    Scan {
        project_ids: Vec<String>,
    },
    Details {
        project_id: String,
    },
    Diff {
        project_id: String,
        path: PathBuf,
    },
    Preferences {
        preferences: Preferences,
    },
    Plan {
        action: Action,
    },
    Apply {
        plan_id: String,
    },
    ApplySecret {
        plan_id: String,
        password: Secret,
        recovery_ack: bool,
    },
    StorageStats {
        vault_id: String,
    },
    Discard {
        plan_id: String,
    },
    /// Mounted disks only; answered even while another task runs.
    Disks,
    /// Answered by the native window, never by the shared service.
    PickFolder {
        title: String,
    },
    File {
        project_id: String,
        path: PathBuf,
    },
    CommitDiff {
        project_id: String,
        commit: String,
    },
    Cancel,
}
struct Prepared {
    created: Instant,
    action: Action,
    heads: HashMap<String, String>,
    drive: Option<Drive>,
}
#[derive(Clone, Serialize)]
struct CachedScan {
    scan: Scan,
    scanned_at_ms: u64,
    total_changes: usize,
}
pub struct DesktopSession {
    pub data_dir: PathBuf,
    provider: Provider,
    busy: AtomicBool,
    cancel: AtomicBool,
    control: Mutex<()>,
    plans: Mutex<HashMap<String, Prepared>>,
    scans: Mutex<HashMap<String, CachedScan>>,
    engine: OnceLock<Result<Arc<dyn SnapshotEngine>>>,
}
struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
impl DesktopSession {
    pub fn native(data_dir: PathBuf) -> Result<Self> {
        Self::new(data_dir, Provider(Arc::new(native_drives()?)))
    }
    pub fn new(data_dir: PathBuf, provider: Provider) -> Result<Self> {
        let data_dir = weka_security::create_private_directories(&data_dir)?;
        Ok(Self {
            data_dir,
            provider,
            busy: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            control: Mutex::new(()),
            plans: Mutex::new(HashMap::new()),
            scans: Mutex::new(HashMap::new()),
            engine: OnceLock::new(),
        })
    }
    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
    pub fn with_snapshot_engine(self, engine: Arc<dyn SnapshotEngine>) -> Self {
        let _ = self.engine.set(Ok(engine));
        self
    }
    fn snapshots(&self) -> Result<Arc<dyn SnapshotEngine>> {
        self.engine
            .get_or_init(|| {
                let engine = weka_snapshot::Kopia::installed(
                    self.data_dir.join("snapshot-state"),
                    weka_security::secrets::native_secret_store()?,
                )?;
                Ok(Arc::new(engine))
            })
            .as_ref()
            .map(Arc::clone)
            .map_err(Clone::clone)
    }
    fn scan_project(&self, app: &App, id: &str) -> Result<Scan> {
        if app.catalog.project(id)?.mode == ProjectMode::Git {
            app.scan(id)
        } else {
            app.scan_with_snapshots(id, self.snapshots()?.as_ref())
        }
    }
    fn plan_stamp(&self, project: &weka_core::Project, scan: &Scan) -> Result<String> {
        let content = if project.mode == ProjectMode::Git {
            None
        } else {
            self.snapshots()?
                .inspect_source(project, true)?
                .content_digest
        };
        weka_core::source_fingerprint(project, &scan.head, content.as_deref())
    }
    fn app(&self) -> Result<App> {
        Ok(Service {
            catalog: Database::open(&self.data_dir.join("catalog.sqlite"))?,
            git: Git::installed()?,
            scanner: MetadataScanner,
            storage: VaultStorage {
                provider: self.provider.clone(),
            },
        })
    }
    pub fn call(&self, request: Request) -> Result<Value> {
        if matches!(request, Request::Disks) {
            let (volumes, drive_error) = self.volumes();
            return Ok(json!({"volumes":volumes,"drive_error":drive_error}));
        }
        let control = self.control.lock().map_err(poison)?;
        if matches!(request, Request::Cancel) {
            let active = self.is_busy();
            if active {
                self.cancel.store(true, Ordering::SeqCst);
            }
            return Ok(json!({"requested":active}));
        }
        if self
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(Error::new("busy", "Another desktop task is active"));
        }
        self.cancel.store(false, Ordering::SeqCst);
        drop(control);
        let _busy = Busy(&self.busy);
        let mut app = self.app()?;
        match request {
            Request::Snapshot => {
                self.follow_moved_disks(&app);
                self.snapshot(&app)
            }
            Request::AddProject { name, path } => {
                if path.to_string_lossy().len() > 4096 {
                    return Err(Error::new("unsafe_path", "Path too long"));
                }
                if app.git.needs_first_version(&path)? {
                    return Err(Error::new(
                        "not_a_repository",
                        "Folder has no recorded version yet",
                    ));
                }
                Ok(serde_json::to_value(app.register(name, path)?)?)
            }
            Request::Rename { project_id, name } => {
                weka_core::valid_id(&project_id)?;
                if name.trim().is_empty() || name.len() > 200 {
                    return Err(Error::new("invalid_name", "Name requires 1..200 bytes"));
                }
                let mut p = app.catalog.project(&project_id)?;
                p.name = name;
                app.catalog.update_project(&p)?;
                Ok(json!(p))
            }
            Request::Scan { project_ids } => {
                bounded_ids(&project_ids)?;
                let mut results = Vec::new();
                for id in project_ids {
                    if self.cancel.load(Ordering::SeqCst) {
                        break;
                    }
                    match self.scan_project(&app, &id) {
                        Ok(scan) => {
                            let cached = self.remember_scan(&id, scan)?;
                            results.push(json!({"project_id":id,"result":cached}));
                        }
                        Err(error) => {
                            self.scans.lock().map_err(poison)?.remove(&id);
                            results.push(json!({"project_id":id,"error":error}));
                        }
                    }
                }
                Ok(json!({"results":results,"cancelled":self.cancel.load(Ordering::SeqCst)}))
            }
            Request::Details { project_id } => self.details(&app, &project_id),
            Request::Diff { project_id, path } => {
                weka_core::valid_id(&project_id)?;
                let p = app.catalog.project(&project_id)?;
                if p.mode == ProjectMode::Snapshot {
                    return Err(Error::new(
                        "snapshot_metadata_only",
                        "Snapshot differences are metadata, not a text merge",
                    ));
                }
                if p.archived {
                    return Err(Error::new("archived", "Project is archived"));
                }
                let versions = app.catalog.versions(&project_id)?;
                Ok(
                    json!({"text":app.git.diff_text(&p.path,&path,versions.first().map(|v|v.git_commit_id.as_str()))?}),
                )
            }
            Request::Preferences { preferences } => {
                preferences.validate()?;
                app.catalog.save_preferences(&json!(preferences))?;
                Ok(json!(preferences))
            }
            Request::Plan { action } => self.prepare(&app, action),
            Request::Apply { plan_id } => self.apply(&mut app, &plan_id, None, false),
            Request::ApplySecret {
                plan_id,
                password,
                recovery_ack,
            } => self.apply(&mut app, &plan_id, Some(&password), recovery_ack),
            Request::StorageStats { vault_id } => {
                weka_core::valid_id(&vault_id)?;
                let vault = app.catalog.vault(&vault_id)?;
                let guard = app.storage.acquire(&vault)?;
                Ok(json!(self.snapshots()?.stats(&vault, guard.as_ref())?))
            }
            Request::Discard { plan_id } => {
                self.plans.lock().map_err(poison)?.remove(&plan_id);
                Ok(json!({"discarded":true}))
            }
            Request::File { project_id, path } => {
                let project = git_project(&app, &project_id)?;
                Ok(json!({"text":app.git.diff_text(&project.path, &path, None)?}))
            }
            Request::CommitDiff { project_id, commit } => {
                let project = git_project(&app, &project_id)?;
                Ok(json!({"text":app.git.show_commit(&project.path, &commit)?}))
            }
            Request::PickFolder { .. } => Err(Error::new(
                "unsupported",
                "Folder window belongs to the native application",
            )),
            Request::Disks | Request::Cancel => unreachable!(),
        }
    }
    fn remember_scan(&self, id: &str, mut scan: Scan) -> Result<CachedScan> {
        let total_changes = scan.changes.len();
        let mut estimate = 0usize;
        let mut keep = 0usize;
        for change in scan.changes.iter().take(500) {
            let cost = 256
                + change.path.as_os_str().len() * 4
                + change
                    .previous_path
                    .as_ref()
                    .map_or(0, |p| p.as_os_str().len() * 4);
            if estimate + cost > 128 * 1024 {
                break;
            }
            estimate += cost;
            keep += 1;
        }
        scan.changes.truncate(keep);
        scan.changes.shrink_to_fit();
        let cached = CachedScan {
            scan,
            scanned_at_ms: weka_core::now_ms()?,
            total_changes,
        };
        let mut scans = self.scans.lock().map_err(poison)?;
        if scans.len() >= 64
            && !scans.contains_key(id)
            && let Some(key) = scans
                .iter()
                .min_by_key(|(_, v)| v.scanned_at_ms)
                .map(|(k, _)| k.clone())
        {
            scans.remove(&key);
        }
        scans.insert(id.into(), cached.clone());
        Ok(cached)
    }
    fn volumes(&self) -> (Vec<Value>, Option<Error>) {
        let (drives, drive_error) = match self.provider.drives() {
            Ok(drives) => (drives, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        let volumes = drives
            .into_iter()
            .map(|drive| {
                let free = self.provider.available_space(&drive.mount_root).ok();
                let total = fs2::total_space(&drive.mount_root).ok();
                json!({"drive":drive,"free_bytes":free,"total_bytes":total})
            })
            .collect::<Vec<_>>();
        (volumes, drive_error)
    }
    /// A signed disk mounted elsewhere keeps its identity: the catalogue follows it.
    /// Anything doubtful is left untouched and simply shown as absent.
    fn follow_moved_disks(&self, app: &App) {
        let Ok(Some(key)) = DiskKey::load(&self.data_dir) else {
            return;
        };
        let (Ok(vaults), Ok(drives)) = (app.catalog.vaults(), self.provider.drives()) else {
            return;
        };
        for vault in vaults {
            if let Ok(Some(moved)) = signature::relocate(&key, &vault, &drives) {
                let _ = app.catalog.relocate_vault(&moved);
            }
        }
    }
    fn signature_state(&self, vault: &weka_core::Vault, live: &Drive) -> Result<SignatureState> {
        let key = DiskKey::load(&self.data_dir)?;
        signature::inspect(key.as_ref(), &vault.path, &vault.id, live)
    }
    /// Backups go only to a disk whose signature is ours, or not made yet.
    fn backup_drive(&self, vault: &weka_core::Vault) -> Result<Drive> {
        let live = vault_drive(&self.provider, &vault.drive)?;
        match self.signature_state(vault, &live)? {
            SignatureState::Valid | SignatureState::Unsigned => Ok(live),
            SignatureState::Invalid | SignatureState::OtherInstallation => Err(Error::new(
                "disk_signature",
                "Disk signature does not match this computer",
            )),
        }
    }
    fn sign_vault(&self, app: &App, vault_id: &str) -> Result<()> {
        let vault = app.catalog.vault(vault_id)?;
        let key = DiskKey::load_or_create(&self.data_dir)?;
        let guard = app.storage.acquire(&vault)?;
        signature::sign(&key, guard.as_ref(), &vault)
    }
    fn sign_first_use(&self, app: &App, vault_id: &str) -> Result<()> {
        let vault = app.catalog.vault(vault_id)?;
        let live = self.backup_drive(&vault)?;
        if self.signature_state(&vault, &live)? == SignatureState::Unsigned {
            self.sign_vault(app, vault_id)?;
        }
        Ok(())
    }
    fn snapshot(&self, app: &App) -> Result<Value> {
        let preferences: Preferences = serde_json::from_value(app.catalog.preferences()?)?;
        preferences.validate()?;
        let (volumes, drive_error) = self.volumes();
        // Only disks plugged in now have an entry; an unreadable one is not "valid".
        let mut signatures = HashMap::new();
        for vault in app.catalog.vaults()? {
            if let Ok(live) = vault_drive(&self.provider, &vault.drive) {
                let state = self
                    .signature_state(&vault, &live)
                    .unwrap_or(SignatureState::Invalid);
                signatures.insert(vault.id, state);
            }
        }
        Ok(
            json!({"signatures":signatures,"projects":app.catalog.all_projects()?,"vaults":app.catalog.vaults()?,"versions":app.catalog.latest_versions()?,"jobs":app.catalog.jobs()?,
            "volumes":volumes,"drive_error":drive_error,"preferences":preferences,"system_language":system_language(),"scans":*self.scans.lock().map_err(poison)?,"version":env!("CARGO_PKG_VERSION")}),
        )
    }
    fn details(&self, app: &App, id: &str) -> Result<Value> {
        weka_core::valid_id(id)?;
        let project = app.catalog.project(id)?;
        let versions = app.catalog.versions(id)?;
        if project.archived {
            return Ok(
                json!({"project":project,"versions":versions,"scan":null,"pending":[],"files":[],"error":{"code":"archived"}}),
            );
        }
        let scan = self.scan_project(app, id)?;
        if project.mode != ProjectMode::Git {
            let stamp = self.snapshots()?.inspect_source(&project, false)?;
            let files = stamp
                .entries
                .iter()
                .filter(|e| !e.directory)
                .take(1000)
                .map(|e| e.path.clone())
                .collect::<Vec<_>>();
            let files_total = stamp.entries.iter().filter(|e| !e.directory).count();
            let pending_total = scan.changes.len();
            let pending = scan.changes.iter().take(1000).cloned().collect::<Vec<_>>();
            let cached = self.remember_scan(id, scan)?;
            return Ok(
                json!({"project":project,"versions":versions,"scan":cached.scan,"working_total":0,"pending":pending,"pending_total":pending_total,"files":files,"files_total":files_total}),
            );
        }
        let pending = app.git.compare(
            &project.path,
            versions.first().map(|v| v.git_commit_id.as_str()),
            &scan.head,
        );
        let (pending, comparison_error) = match pending {
            Ok(v) => (v, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let mut files = app.git.tracked_files(&project.path)?;
        let files_total = files.len();
        let readme = app.git.readme(&project.path, &files);
        let commits = app.git.history(&project.path, 100)?;
        files.truncate(1000);
        let mut pending = pending;
        let pending_total = pending.len();
        pending.truncate(1000);
        let cached = self.remember_scan(id, scan)?;
        Ok(
            json!({"project":project,"versions":versions,"scan":cached.scan,"working_total":cached.total_changes,"pending":pending,"pending_total":pending_total,"files":files,"files_total":files_total,"comparison_error":comparison_error,"readme":readme,"commits":commits}),
        )
    }
    fn prepare(&self, app: &App, action: Action) -> Result<Value> {
        let mut heads = HashMap::new();
        let mut drive = None;
        let preview = match &action {
            Action::Sync {
                projects,
                vault_id,
                message,
            } => {
                if message.len() > 1024 {
                    return Err(Error::new("invalid_message", "Message too long"));
                }
                bounded_ids(projects)?;
                weka_core::valid_id(vault_id)?;
                let vault = app.catalog.vault(vault_id)?;
                drive = Some(self.backup_drive(&vault)?);
                let mut rows = Vec::new();
                for id in projects {
                    let p = app.catalog.project(id)?;
                    let scan = self.scan_project(app, id)?;
                    if p.mode == ProjectMode::Git && !scan.changes.is_empty() {
                        return Err(Error::new(
                            "uncommitted_changes",
                            "Commit changed/untracked files with Git first",
                        ));
                    }
                    let stamp = self.plan_stamp(&p, &scan)?;
                    heads.insert(id.clone(), stamp);
                    let left_out = match p.mode {
                        ProjectMode::Git => Some(app.git.left_out(&p.path)?),
                        _ => None,
                    };
                    rows.push(json!({"id":id,"name":p.name,"head":scan.head,"path":p.path,"mode":p.mode,"exclusions":p.exclusions,"left_out":left_out}));
                }
                json!({"kind":"sync","projects":rows,"vault":vault,"message":message,"scope":"mode_specific"})
            }
            Action::Initialize { mount, name } => {
                if name.is_empty()
                    || name.len() > 80
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    return Err(Error::new("invalid_name", "Invalid vault name"));
                }
                let current = self
                    .provider
                    .drives()?
                    .into_iter()
                    .find(|v| v.mount_root == *mount)
                    .ok_or_else(|| Error::new("drive_absent", "Volume not mounted"))?;
                if !current.external || current.read_only || current.filesystem != "ext4" {
                    return Err(Error::new(
                        "unsafe_volume",
                        "Writable external ext4 volume required",
                    ));
                }
                let target = weka_security::child(mount, Path::new(name))?;
                if target.exists() {
                    return Err(Error::new("target_exists", "Vault destination exists"));
                }
                drive = Some(current.clone());
                json!({"kind":"initialize","drive":current,"target":target})
            }
            Action::Archive { project_id } => {
                weka_core::valid_id(project_id)?;
                let project = app.catalog.project(project_id)?;
                json!({"kind":"archive","project":project,"preserve_files_and_history":true})
            }
            Action::Restore { version_id, target } => {
                weka_core::valid_id(version_id)?;
                let mut version = app.catalog.version(version_id)?;
                safe_target(app, target)?;
                let vault = app.catalog.vault(&version.vault_id)?;
                drive = Some(vault_drive(&self.provider, &vault.drive)?);
                if let Some(stamp) = version.source_stamp.as_mut() {
                    stamp.entries.clear();
                }
                json!({"kind":"restore","version":version,"target":target})
            }
            Action::Register {
                name,
                path,
                mode,
                exclusions,
            } => {
                if *mode == ProjectMode::Git {
                    return Err(Error::new("unsupported", "Use ordinary Git registration"));
                }
                weka_core::validate_exclusions(exclusions)?;
                if name.trim().is_empty() || name.len() > 200 {
                    return Err(Error::new("invalid_name", "Invalid project name"));
                }
                let links = source_links(path, *mode, exclusions)?;
                json!({"kind":"register","name":name,"target":path,"mode":mode,"exclusions":exclusions,"links":links,"catalogue_format_upgrade":2})
            }
            Action::SetupSnapshots { vault_id } => {
                weka_core::valid_id(vault_id)?;
                let vault = app.catalog.vault(vault_id)?;
                drive = Some(self.backup_drive(&vault)?);
                json!({"kind":"setup_snapshots","vault":vault,"target":vault.path.join("kopia"),"catalogue_format_upgrade":2,"recovery_secret_required":true})
            }
            Action::Policy {
                project_id,
                exclusions,
            } => {
                weka_core::valid_id(project_id)?;
                weka_core::validate_exclusions(exclusions)?;
                let project = app.catalog.project(project_id)?;
                if project.mode == ProjectMode::Git {
                    return Err(Error::new("unsafe_exclusion", "Git policy uses .gitignore"));
                }
                let links = source_links(&project.path, project.mode, exclusions)?;
                json!({"kind":"policy","project":project,"exclusions":exclusions,"links":links})
            }
            Action::Resume { job_id } => {
                weka_core::valid_id(job_id)?;
                let job = app.catalog.job(job_id)?;
                let vault = app.catalog.vault(&job.version.vault_id)?;
                drive = Some(self.backup_drive(&vault)?);
                json!({"kind":"resume","job_id":job.id,"project_id":job.version.project_id,"mode":job.version.mode,"target":vault.path})
            }
            Action::Verify { version_id } => {
                weka_core::valid_id(version_id)?;
                let version = app.catalog.version(version_id)?;
                let vault = app.catalog.vault(&version.vault_id)?;
                drive = Some(vault_drive(&self.provider, &vault.drive)?);
                json!({"kind":"verify","version_id":version.id,"mode":version.mode,"bytes":version.source_stamp.map(|s|s.bytes),"target":vault.path})
            }
            Action::CreateRepo {
                name,
                path,
                message,
            } => {
                if name.trim().is_empty() || name.len() > 200 {
                    return Err(Error::new("invalid_name", "Name requires 1..200 bytes"));
                }
                valid_message(message)?;
                if !app.git.needs_first_version(path)? {
                    return Err(Error::new("source_changed", "Repository already exists"));
                }
                let census = app.git.census(path)?;
                json!({"kind":"create_repo","name":name,"target":path,"message":message,"files_total":census.files,"bytes":census.bytes,"ignored":census.ignored,"left_out":app.git.left_out(path)?,"sensitive":census.sensitive})
            }
            Action::Commit {
                project_id,
                message,
                vault_id,
            } => {
                valid_message(message)?;
                let project = git_project(app, project_id)?;
                if project.mode != ProjectMode::Git {
                    return Err(Error::new("unsupported", "Git projects only"));
                }
                let vault = match vault_id {
                    Some(id) => {
                        weka_core::valid_id(id)?;
                        let vault = app.catalog.vault(id)?;
                        drive = Some(self.backup_drive(&vault)?);
                        Some(vault)
                    }
                    None => None,
                };
                let scan = self.scan_project(app, project_id)?;
                if scan.changes.is_empty() {
                    return Err(Error::new("nothing_to_record", "No change to record"));
                }
                let stamp = app
                    .git
                    .pending_stamp(&project.path, &scan.head, &scan.changes)?;
                heads.insert(project_id.clone(), stamp);
                let sensitive = scan
                    .changes
                    .iter()
                    .filter(|c| c.kind != "deleted" && weka_git::local::looks_sensitive(&c.path))
                    .take(100)
                    .map(|c| &c.path)
                    .collect::<Vec<_>>();
                let changes = scan.changes.iter().take(200).collect::<Vec<_>>();
                json!({"kind":"commit","project":project,"target":project.path,"message":message,"changes":changes,"files_total":scan.changes.len(),"sensitive":sensitive,"left_out":app.git.left_out(&project.path)?,"vault":vault})
            }
            Action::Sign { vault_id } => {
                weka_core::valid_id(vault_id)?;
                let vault = app.catalog.vault(vault_id)?;
                let live = vault_drive(&self.provider, &vault.drive)?;
                let state = self.signature_state(&vault, &live)?;
                drive = Some(live);
                json!({"kind":"sign","vault":vault,"target":vault.path,"signature":state})
            }
        };
        let mut plans = self.plans.lock().map_err(poison)?;
        plans.retain(|_, v| v.created.elapsed() < Duration::from_secs(120));
        if plans.len() >= 16 {
            return Err(Error::new("plan_limit", "Too many unconfirmed plans"));
        }
        let id = weka_core::id();
        plans.insert(
            id.clone(),
            Prepared {
                created: Instant::now(),
                action,
                heads,
                drive,
            },
        );
        Ok(json!({"id":id,"expires_at_ms":weka_core::now_ms()?+120_000,"preview":preview}))
    }
    fn apply(
        &self,
        app: &mut App,
        id: &str,
        password: Option<&Secret>,
        recovery_ack: bool,
    ) -> Result<Value> {
        weka_core::valid_id(id)?;
        let prepared = self
            .plans
            .lock()
            .map_err(poison)?
            .remove(id)
            .ok_or_else(|| Error::new("plan_missing", "Plan missing or already consumed"))?;
        if prepared.created.elapsed() >= Duration::from_secs(120) {
            return Err(Error::new("plan_expired", "Plan expired"));
        }
        if let Some(drive) = &prepared.drive {
            check_drive(&self.provider, drive)?;
        }
        match prepared.action {
            Action::Sync {
                projects,
                vault_id,
                message,
            } => {
                self.sign_first_use(app, &vault_id)?;
                let mut results = Vec::new();
                for project in projects {
                    if self.cancel.load(Ordering::SeqCst) {
                        break;
                    }
                    let p = app.catalog.project(&project)?;
                    let current = self.scan_project(app, &project)?;
                    let stamp = self.plan_stamp(&p, &current)?;
                    if prepared.heads.get(&project) != Some(&stamp)
                        || p.mode == ProjectMode::Git && !current.changes.is_empty()
                    {
                        return Err(Error::new("source_changed", "Plan source changed"));
                    }
                    let result = if p.mode == ProjectMode::Git {
                        app.sync_named_checked(
                            &project,
                            &vault_id,
                            true,
                            &message,
                            prepared.heads.get(&project).map(String::as_str),
                        )
                    } else {
                        app.sync_snapshot_named_checked(
                            &project,
                            &vault_id,
                            self.snapshots()?.as_ref(),
                            true,
                            &message,
                            prepared.heads.get(&project).map(String::as_str),
                        )
                    };
                    match result {
                        Ok(job) => results.push(json!({"project_id":project,"job":job})),
                        Err(error) => {
                            results.push(json!({"project_id":project,"error":error}));
                            break;
                        }
                    }
                }
                Ok(json!({"results":results,"cancelled":self.cancel.load(Ordering::SeqCst)}))
            }
            Action::Initialize { mount: _, name } => {
                let drive = prepared
                    .drive
                    .ok_or_else(|| Error::new("invalid_data", "Missing planned volume"))?;
                let vault = app.initialize_vault(&drive, &name)?;
                // The backup folder exists either way; an unsigned one is shown as such.
                let signed = self.sign_vault(app, &vault.id).is_ok();
                let mut result = json!(vault);
                result["signed"] = signed.into();
                Ok(result)
            }
            Action::Archive { project_id } => {
                let mut project = app.catalog.project(&project_id)?;
                project.archived = true;
                app.catalog.update_project(&project)?;
                self.scans.lock().map_err(poison)?.remove(&project_id);
                Ok(json!({"archived":true,"project_id":project_id}))
            }
            Action::Restore { version_id, target } => {
                safe_target(app, &target)?;
                if app.catalog.version(&version_id)?.mode == ProjectMode::Git {
                    app.restore(&version_id, &target, true)?;
                } else {
                    app.restore_with_snapshots(
                        &version_id,
                        &target,
                        self.snapshots()?.as_ref(),
                        true,
                    )?;
                }
                Ok(json!({"restored":true,"target":target}))
            }
            Action::Register {
                name,
                path,
                mode,
                exclusions,
            } => Ok(json!(app.register_mode(
                name,
                path,
                mode,
                exclusions,
                self.snapshots()?.as_ref(),
                true
            )?)),
            Action::SetupSnapshots { vault_id } => {
                let secret = password
                    .ok_or_else(|| Error::new("secret_required", "Recovery password required"))?;
                app.initialize_snapshots(
                    &vault_id,
                    self.snapshots()?.as_ref(),
                    secret,
                    true,
                    recovery_ack,
                )?;
                Ok(json!({"snapshot_repository_ready":true,"vault_id":vault_id}))
            }
            Action::Policy {
                project_id,
                mut exclusions,
            } => {
                let mut project = app.catalog.project(&project_id)?;
                if project.mode == ProjectMode::Hybrid
                    && !exclusions.iter().any(|p| p == Path::new(".git"))
                {
                    exclusions.push(".git".into());
                }
                weka_core::validate_exclusions(&exclusions)?;
                project.exclusions = exclusions;
                self.snapshots()?.inspect_source(&project, false)?;
                app.catalog.update_project(&project)?;
                self.scans.lock().map_err(poison)?.remove(&project_id);
                Ok(json!({"policy_updated":true,"project_id":project_id}))
            }
            Action::Resume { job_id } => Ok(json!(app.resume_snapshot_job(
                &job_id,
                self.snapshots()?.as_ref(),
                true
            )?)),
            Action::Verify { version_id } => {
                let version = app.catalog.version(&version_id)?;
                let vault = app.catalog.vault(&version.vault_id)?;
                let guard = app.storage.acquire(&vault)?;
                if matches!(version.mode, ProjectMode::Git | ProjectMode::Hybrid) {
                    let bare = guard
                        .child(&PathBuf::from("git").join(format!("{}.git", version.project_id)))?;
                    app.git.verify(&bare, &version)?;
                }
                if version.mode != ProjectMode::Git {
                    let artifact = weka_core::SnapshotArtifact {
                        snapshot_id: version
                            .kopia_snapshot_id
                            .ok_or_else(|| Error::new("invalid_data", "Snapshot ID missing"))?,
                        root_id: version
                            .kopia_root_id
                            .ok_or_else(|| Error::new("invalid_data", "Root missing"))?,
                    };
                    self.snapshots()?
                        .verify(&vault, guard.as_ref(), &artifact)?;
                }
                guard.check()?;
                Ok(json!({"integrity_verified":true,"version_id":version_id}))
            }
            Action::CreateRepo {
                name,
                path,
                message,
            } => {
                app.git.create_repository(&path, &message)?;
                Ok(json!(app.register(name, path)?))
            }
            Action::Commit {
                project_id,
                message,
                vault_id,
            } => {
                let project = git_project(app, &project_id)?;
                let scan = self.scan_project(app, &project_id)?;
                let stamp = app
                    .git
                    .pending_stamp(&project.path, &scan.head, &scan.changes)?;
                if prepared.heads.get(&project_id) != Some(&stamp) {
                    return Err(Error::new("source_changed", "Files changed since preview"));
                }
                let commit = app.git.commit_all(&project.path, &message)?;
                // From here the version exists on this computer, whatever the disk does.
                let mut results = Vec::new();
                if let Some(vault_id) = vault_id {
                    let copied = self.sign_first_use(app, &vault_id).and_then(|()| {
                        app.sync_named_checked(&project_id, &vault_id, true, &message, None)
                    });
                    results.push(match copied {
                        Ok(job) => json!({"project_id":project_id,"job":job}),
                        Err(error) => json!({"project_id":project_id,"error":error}),
                    });
                }
                match self.scan_project(app, &project_id) {
                    Ok(scan) => {
                        self.remember_scan(&project_id, scan)?;
                    }
                    Err(_) => {
                        self.scans.lock().map_err(poison)?.remove(&project_id);
                    }
                }
                Ok(json!({"commit":commit,"results":results}))
            }
            Action::Sign { vault_id } => {
                self.sign_vault(app, &vault_id)?;
                Ok(json!({"signed":true,"vault_id":vault_id}))
            }
        }
    }
}
fn poison<T>(_: std::sync::PoisonError<T>) -> Error {
    Error::new("internal", "Desktop state unavailable")
}
fn valid_message(message: &str) -> Result<()> {
    if message.trim().is_empty() || message.len() > 1024 {
        return Err(Error::new(
            "invalid_message",
            "Describe the version in 1..1024 bytes",
        ));
    }
    Ok(())
}
/// Shortcuts a snapshot refuses; the person decides to leave them out.
fn source_links(path: &Path, mode: ProjectMode, exclusions: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut exclusions = exclusions.to_vec();
    if mode == ProjectMode::Hybrid {
        exclusions.push(".git".into());
    }
    weka_scanner::tree::links(&weka_core::Project {
        id: String::new(),
        name: String::new(),
        path: path.to_owned(),
        mode,
        archived: false,
        exclusions,
    })
}
fn git_project(app: &App, id: &str) -> Result<weka_core::Project> {
    weka_core::valid_id(id)?;
    let project = app.catalog.project(id)?;
    if project.archived {
        return Err(Error::new("archived", "Project is archived"));
    }
    if project.mode == ProjectMode::Snapshot {
        return Err(Error::new("unsupported", "Git projects only"));
    }
    Ok(project)
}
fn bounded_ids(ids: &[String]) -> Result<()> {
    if ids.is_empty() || ids.len() > 100 {
        return Err(Error::new("scan_limit", "Select 1..100 projects"));
    }
    let mut unique = HashSet::new();
    for id in ids {
        weka_core::valid_id(id)?;
        if !unique.insert(id) {
            return Err(Error::new("invalid_id", "Duplicate project"));
        }
    }
    Ok(())
}
/// Plans bind the mount seen now, not the device number of an earlier plug.
fn vault_drive(provider: &Provider, recorded: &Drive) -> Result<Drive> {
    live_drive(provider, recorded, Drive::is_same_volume)
}
/// Exact match with the planned mount: a replug after the plan is refused.
fn check_drive(provider: &Provider, planned: &Drive) -> Result<()> {
    live_drive(provider, planned, Drive::eq).map(|_| ())
}
fn live_drive(
    provider: &Provider,
    expected: &Drive,
    matches: fn(&Drive, &Drive) -> bool,
) -> Result<Drive> {
    let current = provider
        .drives()?
        .into_iter()
        .find(|v| v.mount_root == expected.mount_root)
        .ok_or_else(|| Error::new("drive_absent", "Volume not mounted"))?;
    if !matches(&current, expected) {
        return Err(Error::new("drive_changed", "Volume changed since plan"));
    }
    if current.read_only || !current.external {
        return Err(Error::new(
            "unsafe_volume",
            "Writable external volume required",
        ));
    }
    Ok(current)
}
fn safe_target(app: &App, target: &Path) -> Result<()> {
    if !target.is_absolute() || target.symlink_metadata().is_ok() {
        return Err(Error::new(
            "target_exists",
            "Absolute new restore target required",
        ));
    }
    let parent = target
        .parent()
        .ok_or_else(|| Error::new("unsafe_path", "Target parent required"))?;
    weka_security::no_symlinks(parent)?;
    for p in app.catalog.all_projects()? {
        if target.starts_with(&p.path) {
            return Err(Error::new(
                "unsafe_scope",
                "Restore cannot be inside a source",
            ));
        }
    }
    for v in app.catalog.vaults()? {
        if target.starts_with(&v.path) {
            return Err(Error::new(
                "unsafe_scope",
                "Restore cannot be inside a vault",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
