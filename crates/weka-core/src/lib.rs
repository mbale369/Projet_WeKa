//! Shared domain, ports and orchestration for the CLI and future desktop.

mod foundation;
mod recovery;
mod smart;
pub use foundation::*;
pub use recovery::*;
use serde::{Deserialize, Serialize};
pub use smart::*;

/// Storage strategy chosen explicitly for a project.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectMode {
    #[default]
    Git,
    Snapshot,
    Hybrid,
}

/// A job can succeed only after verification of all required artifacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Planned,
    Running,
    Partial,
    Verified,
    Failed,
    Cancelled,
}

impl JobState {
    /// Partial completion must never be presented as a complete backup.
    pub const fn is_verified(self) -> bool {
        matches!(self, Self::Verified)
    }
}

#[cfg(test)]
mod tests {
    use super::JobState;
    #[test]
    fn ordinary_versions_keep_the_legacy_manifest_shape() {
        let id = "00000000-0000-4000-8000-000000000001";
        let value = serde_json::json!({"schema":1,"id":id,"project_id":id,"vault_id":id,"git_commit_id":"a".repeat(40),"git_ref":format!("refs/heads/weka/{id}"),"created_at_ms":1,"state":"verified"});
        let mut version: super::Version = serde_json::from_value(value).unwrap();
        assert!(!version.recovered);
        assert!(
            serde_json::to_value(&version)
                .unwrap()
                .get("recovered")
                .is_none()
        );
        version.recovered = true;
        assert_eq!(serde_json::to_value(version).unwrap()["recovered"], true);
    }

    #[test]
    fn only_verified_is_a_success() {
        assert!(JobState::Verified.is_verified());
        for state in [
            JobState::Planned,
            JobState::Running,
            JobState::Partial,
            JobState::Failed,
            JobState::Cancelled,
        ] {
            assert!(!state.is_verified(), "{state:?} must not imply success");
        }
    }

    #[test]
    fn foundation_project_json_without_archive_flag_remains_compatible() {
        let project: super::Project=serde_json::from_value(serde_json::json!({"id":"00000000-0000-4000-8000-000000000001","name":"Synthetic legacy project","path":"/synthetic/source","mode":"git"})).unwrap();
        assert!(!project.archived);
    }
}
