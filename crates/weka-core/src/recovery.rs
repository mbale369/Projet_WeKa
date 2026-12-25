//! Recovered catalogues contain validated artifacts, not guessed original settings.
use crate::{Error, Job, Project, ProjectMode, Result, Vault};
#[derive(Debug, Clone)]
pub struct RecoveryBatch {
    pub vault: Vault,
    pub projects: Vec<Project>,
    pub jobs: Vec<Job>,
}
pub fn validate_recovery_batch(batch: &RecoveryBatch) -> Result<()> {
    use std::collections::HashSet;
    crate::valid_id(&batch.vault.id)?;
    if batch.projects.is_empty()
        || batch.projects.len() > 1000
        || batch.jobs.is_empty()
        || batch.jobs.len() > 1000
    {
        return Err(Error::new(
            "recovery_limit",
            "Expected 1..1000 projects and versions",
        ));
    }
    let mut projects = HashSet::new();
    let mut paths = HashSet::new();
    for project in &batch.projects {
        crate::valid_id(&project.id)?;
        crate::validate_exclusions(&project.exclusions)?;
        if !project.archived
            || !project.path.is_absolute()
            || project.name.is_empty()
            || project.name.len() > 200
            || !projects.insert(project.id.clone())
            || !paths.insert(project.path.clone())
        {
            return Err(Error::new(
                "recovery_metadata",
                "Recovered projects must be distinct and archived until explicit source activation",
            ));
        }
    }
    let mut versions = HashSet::new();
    let mut jobs = HashSet::new();
    for job in &batch.jobs {
        let v = &job.version;
        crate::valid_id(&job.id)?;
        crate::valid_id(&v.id)?;
        crate::valid_id(&v.project_id)?;
        crate::validate_exclusions(&v.exclusions)?;
        if !job.state.is_verified()
            || !v.state.is_verified()
            || !v.recovered
            || v.vault_id != batch.vault.id
            || v.job_id.as_deref() != Some(&job.id)
            || job.error_code.is_some()
            || !projects.contains(&v.project_id)
            || !versions.insert(v.id.clone())
            || !jobs.insert(job.id.clone())
            || v.message.len() > 1024
        {
            return Err(Error::new(
                "recovery_metadata",
                "Inconsistent recovered version/job metadata",
            ));
        }
        let git = v.mode != ProjectMode::Snapshot;
        if git
            && (!matches!(v.git_commit_id.len(), 40 | 64)
                || !v.git_commit_id.bytes().all(|b| b.is_ascii_hexdigit())
                || v.git_ref != format!("refs/heads/weka/{}", v.id))
        {
            return Err(Error::new(
                "recovery_metadata",
                "Unsupported Git identity in manifest",
            ));
        }
        if (v.mode == ProjectMode::Git && v.schema != 1)
            || (v.mode != ProjectMode::Git
                && (v.schema != 2
                    || v.kopia_snapshot_id.is_none()
                    || v.kopia_root_id.is_none()
                    || !v.source_stamp.as_ref().is_some_and(|s| {
                        s.entries.is_empty()
                            && s.content_digest.as_ref().is_some_and(|d| {
                                d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit())
                            })
                    })))
        {
            return Err(Error::new(
                "recovery_metadata",
                "Unsupported or incomplete snapshot manifest",
            ));
        }
    }
    Ok(())
}
