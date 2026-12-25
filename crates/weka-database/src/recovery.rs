//! Atomic import into an empty new catalogue; never repair an existing one in place.
use super::*;
impl Database {
    pub fn import_recovered(&mut self, batch: &weka_core::RecoveryBatch) -> Result<()> {
        weka_core::validate_recovery_batch(batch)?;
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db)?;
        let existing:u64=tx.query_row("SELECT (SELECT count(*) FROM projects)+(SELECT count(*) FROM vaults)+(SELECT count(*) FROM versions)+(SELECT count(*) FROM jobs)",[],|r|r.get::<_,i64>(0)).map_err(db)?.try_into().map_err(|_|Error::new("database","Invalid catalogue count"))?;
        if existing != 0 {
            return Err(Error::new(
                "recovery_target_not_empty",
                "Recovery imports require an empty new catalogue",
            ));
        }
        for p in &batch.projects {
            tx.execute(
                "INSERT INTO projects VALUES(?1,?2,?3)",
                params![
                    p.id,
                    p.path.to_str().ok_or_else(|| Error::new(
                        "path_encoding",
                        "Recovered source path requires UTF-8"
                    ))?,
                    json(p)?
                ],
            )
            .map_err(db)?;
        }
        let v = &batch.vault;
        tx.execute(
            "INSERT INTO vaults VALUES(?1,?2,?3)",
            params![
                v.id,
                v.path
                    .to_str()
                    .ok_or_else(|| Error::new("path_encoding", "Vault path requires UTF-8"))?,
                json(v)?
            ],
        )
        .map_err(db)?;
        for job in &batch.jobs {
            let v = &job.version;
            tx.execute(
                "INSERT INTO jobs VALUES(?1,?2,?3)",
                params![job.id, v.project_id, json(job)?],
            )
            .map_err(db)?;
            tx.execute(
                "INSERT INTO versions VALUES(?1,?2,?3,?4)",
                params![v.id, v.project_id, v.vault_id, json(v)?],
            )
            .map_err(db)?;
        }
        tx.execute_batch("INSERT INTO schema_migrations VALUES(3,strftime('%Y-%m-%dT%H:%M:%fZ','now')); PRAGMA user_version=3;").map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use weka_core::{Drive, JobState, ProjectMode};
    fn root() -> std::path::PathBuf {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.weka-test-runs")
            .canonicalize()
            .unwrap();
        let root = parent.join(format!("database-reliability-{}", weka_core::id()));
        std::fs::create_dir(&root).unwrap();
        root
    }
    fn records(root: &Path) -> (Project, Vault) {
        let p = Project {
            id: weka_core::id(),
            name: "database fixture".into(),
            path: root.join("source"),
            mode: ProjectMode::Git,
            archived: true,
            exclusions: vec![],
        };
        let v = Vault {
            schema: 1,
            id: weka_core::id(),
            path: root.join("vault"),
            drive: Drive {
                volume_id: "synthetic".into(),
                mount_root: root.into(),
                device_id: 1,
                filesystem: "ext4".into(),
                external: true,
                read_only: false,
            },
        };
        (p, v)
    }
    fn job(p: &Project, v: &Vault, recovered: bool) -> Job {
        let id = weka_core::id();
        let version = weka_core::id();
        serde_json::from_value(serde_json::json!({"id":id,"state":"verified","error_code":null,"version":{"schema":1,"id":version,"project_id":p.id,"vault_id":v.id,"git_commit_id":"a".repeat(40),"git_ref":format!("refs/heads/weka/{version}"),"created_at_ms":1,"state":"verified","mode":"git","job_id":id,"message":"x".repeat(1024),"recovered":recovered}})).unwrap()
    }
    #[test]
    fn sqlite_page_quota_does_not_finalize_or_erase_previous_versions() {
        let root = root();
        let mut db = Database::open(&root.join("catalog.sqlite")).unwrap();
        let (p, v) = records(&root);
        db.add_project(&p).unwrap();
        db.add_vault(&v).unwrap();
        for _ in 0..2 {
            let j = job(&p, &v, false);
            db.save_job(&j).unwrap();
            db.finish(&j).unwrap();
        }
        let mut pending = job(&p, &v, false);
        pending.state = JobState::Running;
        pending.version.state = JobState::Running;
        db.save_job(&pending).unwrap();
        let pages: i64 = db
            .connection
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap();
        db.connection
            .pragma_update(None, "max_page_count", pages)
            .unwrap();
        let before = db
            .versions(&p.id)
            .unwrap()
            .into_iter()
            .map(|v| v.id)
            .collect::<Vec<_>>();
        pending.state = JobState::Verified;
        pending.version.state = JobState::Verified;
        assert_eq!(db.finish(&pending).unwrap_err().code, "database");
        assert_eq!(
            db.versions(&p.id)
                .unwrap()
                .into_iter()
                .map(|v| v.id)
                .collect::<Vec<_>>(),
            before
        );
        assert_eq!(db.job(&pending.id).unwrap().state, JobState::Running);
    }
    #[test]
    fn recovered_import_is_atomic_on_a_new_catalogue() {
        let root = root();
        let mut db = Database::open(&root.join("new.sqlite")).unwrap();
        let (p, v) = records(&root);
        let jobs = vec![job(&p, &v, true), job(&p, &v, true)];
        let blocked = jobs[1].version.id.clone();
        db.connection.execute_batch(&format!("CREATE TRIGGER fixture_failure BEFORE INSERT ON versions WHEN NEW.id='{blocked}' BEGIN SELECT RAISE(ABORT,'injected fixture failure'); END;")).unwrap();
        let batch = weka_core::RecoveryBatch {
            vault: v,
            projects: vec![p],
            jobs,
        };
        assert!(db.import_recovered(&batch).is_err());
        for table in ["projects", "vaults", "versions", "jobs"] {
            let n: i64 = db
                .connection
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0);
        }
        assert_eq!(
            db.connection
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
    #[test]
    fn recovered_import_never_overwrites_a_populated_catalogue() {
        let root = root();
        let mut db = Database::open(&root.join("existing.sqlite")).unwrap();
        let (p, v) = records(&root);
        db.add_project(&p).unwrap();
        db.add_vault(&v).unwrap();
        let first = job(&p, &v, false);
        db.save_job(&first).unwrap();
        db.finish(&first).unwrap();
        let batch = weka_core::RecoveryBatch {
            vault: v,
            projects: vec![p.clone()],
            jobs: vec![job(&p, &db.vaults().unwrap()[0], true)],
        };
        assert_eq!(
            db.import_recovered(&batch).unwrap_err().code,
            "recovery_target_not_empty"
        );
        assert_eq!(db.versions(&p.id).unwrap()[0].id, first.version.id);
    }
}
