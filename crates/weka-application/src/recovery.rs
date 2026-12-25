//! Validate immutable manifests/artifacts before importing into a new catalogue.
use super::*;
use std::{collections::BTreeMap, io::Read};
use weka_core::{Job, JobState, Project, RecoveryBatch, SnapshotArtifact, Version};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryBinding {
    pub project_id: String,
    pub name: Option<String>,
    pub source: Option<PathBuf>,
}
fn new_directory(path: &Path) -> Result<()> {
    if path.symlink_metadata().is_ok() {
        return Err(Error::new(
            "target_exists",
            "Recovery directory must be new",
        ));
    }
    let builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    let mut builder = builder;
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    Ok(())
}
fn bounded_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    if !path.symlink_metadata()?.is_file() {
        return Err(Error::new(
            "recovery_metadata",
            "Manifest must be a regular file",
        ));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Err(Error::new("recovery_limit", "Manifest exceeds one MiB"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}
fn collect(
    session: &dyn weka_core::VaultSession,
    vault: &weka_core::Vault,
    target: &Path,
    bindings: &[RecoveryBinding],
) -> Result<(RecoveryBatch, Value)> {
    let mut versions = Vec::new();
    let mut bytes = 0;
    let mut temporary = 0;
    for project in std::fs::read_dir(session.child(Path::new("manifests"))?)? {
        let project = project?;
        let name = project
            .file_name()
            .into_string()
            .map_err(|_| Error::new("recovery_metadata", "Manifest project requires UTF-8 UUID"))?;
        weka_core::valid_id(&name)?;
        let directory = session.child(&PathBuf::from("manifests").join(&name))?;
        if !directory.is_dir() {
            return Err(Error::new(
                "recovery_metadata",
                "Manifest project entry must be a directory",
            ));
        }
        for item in std::fs::read_dir(directory)? {
            let item = item?;
            let file = item
                .file_name()
                .into_string()
                .map_err(|_| Error::new("recovery_metadata", "Manifest filename requires UTF-8"))?;
            if let Some(id) = file.strip_prefix('.').and_then(|s| s.strip_suffix(".tmp")) {
                weka_core::valid_id(id)?;
                temporary += 1;
                if temporary > 1000 {
                    return Err(Error::new("recovery_limit", "Too many temporary manifests"));
                }
                continue;
            }
            let id = file
                .strip_suffix(".json")
                .ok_or_else(|| Error::new("recovery_metadata", "Unexpected manifest file"))?;
            weka_core::valid_id(id)?;
            let path = session.child(&PathBuf::from("manifests").join(&name).join(&file))?;
            bytes += path.metadata()?.len();
            if bytes > 16 * 1024 * 1024 || versions.len() >= 1000 {
                return Err(Error::new(
                    "recovery_limit",
                    "Recovery manifest census exceeds the announced limit",
                ));
            }
            let mut version: Version = bounded_json(&path)?;
            if version.id != id
                || version.project_id != name
                || version.vault_id != vault.id
                || !version.state.is_verified()
            {
                return Err(Error::new(
                    "recovery_metadata",
                    "Manifest path, identity or final state mismatch",
                ));
            }
            if version
                .source_stamp
                .as_ref()
                .is_some_and(|s| !s.entries.is_empty())
            {
                return Err(Error::new(
                    "recovery_metadata",
                    "Unexpected full index in immutable manifest",
                ));
            }
            version.recovered = true;
            versions.push(version);
        }
        session.check()?;
    }
    versions.sort_by(|a, b| (a.created_at_ms, &a.id).cmp(&(b.created_at_ms, &b.id)));
    let mut mapping = BTreeMap::new();
    for binding in bindings {
        weka_core::valid_id(&binding.project_id)?;
        if mapping
            .insert(binding.project_id.clone(), binding)
            .is_some()
        {
            return Err(Error::new("recovery_metadata", "Duplicate source binding"));
        }
    }
    let mut projects = BTreeMap::new();
    for v in &versions {
        let binding = mapping.get(&v.project_id);
        let path = if let Some(source) = binding.and_then(|b| b.source.as_ref()) {
            let source = weka_security::no_symlinks(source)?;
            if !source.is_dir()
                || source.starts_with(&vault.path)
                || vault.path.starts_with(&source)
                || source.starts_with(target)
                || target.starts_with(&source)
            {
                return Err(Error::new(
                    "unsafe_scope",
                    "Recovery source binding conflicts with vault/target",
                ));
            }
            source
        } else {
            target.join("unbound-sources").join(&v.project_id)
        };
        projects.insert(
            v.project_id.clone(),
            Project {
                id: v.project_id.clone(),
                name: binding
                    .and_then(|b| b.name.clone())
                    .unwrap_or_else(|| format!("Recovered {}", v.project_id)),
                path,
                mode: v.mode,
                archived: true,
                exclusions: v.exclusions.clone(),
            },
        );
    }
    if mapping.keys().any(|id| !projects.contains_key(id)) {
        return Err(Error::new(
            "recovery_metadata",
            "Source map references a project absent from manifests",
        ));
    }
    let jobs = versions
        .into_iter()
        .map(|mut v| {
            // Snapshot jobs need their original tag for association checks.
            let id = if v.mode == ProjectMode::Git {
                v.job_id.clone().unwrap_or_else(weka_core::id)
            } else {
                v.job_id
                    .clone()
                    .ok_or_else(|| Error::new("recovery_metadata", "Snapshot job tag is missing"))?
            };
            v.job_id = Some(id.clone());
            Ok(Job {
                id,
                state: JobState::Verified,
                error_code: None,
                version: v,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let batch = RecoveryBatch {
        vault: vault.clone(),
        projects: projects.into_values().collect(),
        jobs,
    };
    weka_core::validate_recovery_batch(&batch)?;
    let summary = json!({"projects":batch.projects.len(),"versions":batch.jobs.len(),"snapshot_versions":batch.jobs.iter().filter(|j|j.version.mode!=ProjectMode::Git).count(),"temporary_manifests_ignored":temporary,"sources_unbound":batch.projects.iter().filter(|p|p.path.starts_with(target)).count(),"original_source_index_reconstructed":false,"target_data_dir":target,"schema":3,"projects_archived":true,"requires_confirmation":true});
    Ok((batch, summary))
}
impl DesktopSession {
    fn recovery_target(&self, vault: &weka_core::Vault, target: &Path) -> Result<PathBuf> {
        if !cfg!(target_os = "linux") {
            return Err(Error::new(
                "unsupported_platform",
                "Catalogue recovery is qualified only for the Linux fixture workflow",
            ));
        }
        if !target.is_absolute() || target.symlink_metadata().is_ok() {
            return Err(Error::new(
                "target_exists",
                "Absolute new recovery catalogue directory required",
            ));
        }
        let target =
            weka_security::child(
                target
                    .parent()
                    .ok_or_else(|| Error::new("unsafe_path", "Recovery parent required"))?,
                Path::new(target.file_name().ok_or_else(|| {
                    Error::new("unsafe_path", "Recovery directory name required")
                })?),
            )?;
        if target.starts_with(&vault.path)
            || vault.path.starts_with(&target)
            || target.starts_with(&self.data_dir)
            || self.data_dir.starts_with(&target)
        {
            return Err(Error::new(
                "unsafe_scope",
                "Recovery target must be outside vault and context data directory",
            ));
        }
        let catalogue = self.data_dir.join("catalog.sqlite");
        if catalogue.exists() {
            let context = Database::open_read_only(&catalogue)?;
            for project in context.all_projects()? {
                if target.starts_with(&project.path) || project.path.starts_with(&target) {
                    return Err(Error::new(
                        "unsafe_scope",
                        "Recovery catalogue overlaps a registered source",
                    ));
                }
            }
        }
        Ok(target)
    }
    pub fn preview_catalogue_recovery(
        &self,
        vault: &weka_core::Vault,
        target: &Path,
        bindings: &[RecoveryBinding],
    ) -> Result<Value> {
        let target = self.recovery_target(vault, target)?;
        let storage = VaultStorage {
            provider: self.provider.clone(),
        };
        let guard = storage.acquire(vault)?;
        let (_, summary) = collect(guard.as_ref(), vault, &target, bindings)?;
        Ok(summary)
    }
    pub fn recover_catalogue(
        &self,
        vault: &weka_core::Vault,
        target: &Path,
        bindings: &[RecoveryBinding],
        approved: bool,
    ) -> Result<Value> {
        if !approved {
            return Err(Error::new(
                "confirmation_required",
                "Catalogue recovery requires independent explicit CLI confirmation",
            ));
        }
        let target = self.recovery_target(vault, target)?;
        let storage = VaultStorage {
            provider: self.provider.clone(),
        };
        let guard = storage.acquire(vault)?;
        let (batch, mut summary) = collect(guard.as_ref(), vault, &target, bindings)?;
        let git = Git::installed()?;
        let scratch = target
            .parent()
            .unwrap()
            .join(format!(".weka-recovery-check-{}", weka_core::id()));
        let mut scratch_created = false;
        let mut verified_bytes = 0u64;
        for job in &batch.jobs {
            let v = &job.version;
            if v.mode != ProjectMode::Snapshot {
                let bare =
                    guard.child(&PathBuf::from("git").join(format!("{}.git", v.project_id)))?;
                git.verify(&bare, v)?;
            }
            if v.mode != ProjectMode::Git {
                if !scratch_created {
                    new_directory(&scratch)?;
                    scratch_created = true;
                }
                let engine = self.snapshots()?;
                let artifact = SnapshotArtifact {
                    snapshot_id: v.kopia_snapshot_id.clone().unwrap(),
                    root_id: v.kopia_root_id.clone().unwrap(),
                };
                let size = engine.recovery_size(vault, guard.as_ref(), &job.id, &artifact)?;
                verified_bytes = verified_bytes
                    .checked_add(size)
                    .ok_or_else(|| Error::new("recovery_limit", "Recovery size overflow"))?;
                if verified_bytes > 16 * 1024 * 1024 {
                    return Err(Error::new(
                        "recovery_limit",
                        "Recovery verification copies are limited to sixteen MiB",
                    ));
                }
                if v.source_stamp
                    .as_ref()
                    .is_none_or(|stamp| stamp.bytes != size)
                {
                    return Err(Error::new(
                        "recovery_metadata",
                        "Snapshot size and manifest index disagree",
                    ));
                }
                let found = engine
                    .find(vault, guard.as_ref(), &job.id)?
                    .ok_or_else(|| {
                        Error::new("recovery_metadata", "Snapshot job tag has no artifact")
                    })?;
                if found.snapshot_id != artifact.snapshot_id || found.root_id != artifact.root_id {
                    return Err(Error::new(
                        "recovery_metadata",
                        "Snapshot pointers disagree with durable job tag",
                    ));
                }
                engine.verify(vault, guard.as_ref(), &artifact)?;
                let restored = scratch.join(&v.id);
                engine.restore_to(vault, guard.as_ref(), &artifact, &restored)?;
                let project = Project {
                    id: v.project_id.clone(),
                    name: String::new(),
                    path: restored,
                    mode: v.mode,
                    archived: false,
                    exclusions: v.exclusions.clone(),
                };
                let actual = engine.inspect_source(&project, true)?;
                if actual.content_digest
                    != v.source_stamp
                        .as_ref()
                        .and_then(|s| s.content_digest.clone())
                {
                    return Err(Error::new(
                        "integrity",
                        "Recovered snapshot content does not match manifest digest",
                    ));
                }
            }
            guard.check()?;
        }
        // No target catalogue is created until the entire census and artifacts pass.
        new_directory(&target)?;
        let mut database = Database::open(&target.join("catalog.sqlite"))?;
        database.import_recovered(&batch)?;
        summary["imported"] = true.into();
        summary["requires_confirmation"] = false.into();
        summary["verified_logical_bytes"] = verified_bytes.into();
        summary["verification_restore_directory"] = if scratch_created {
            json!(scratch)
        } else {
            Value::Null
        };
        Ok(summary)
    }
}
