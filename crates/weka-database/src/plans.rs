//! Durable coordination, separate from the version catalogue. No approval token.
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{fs::OpenOptions, path::Path, time::Duration};
use weka_core::{Error, Result};

pub struct PlanRecord {
    pub id: String,
    pub body: String,
    pub digest: String,
    pub status: String,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
    pub result: Option<String>,
}

pub struct PlanStore(Connection);
fn db(_: rusqlite::Error) -> Error {
    Error::new("plan_database", "Plan coordination operation failed")
}
fn hash(id: &str, body: &str, created: u64, expires: u64) -> String {
    let mut digest = Sha256::new();
    digest.update(format!("{id}:{created}:{expires}:").as_bytes());
    digest.update(body.as_bytes());
    format!("{:x}", digest.finalize())
}
fn sql_time(value: u64) -> Result<i64> {
    i64::try_from(value).map_err(|_| Error::new("clock", "Timestamp out of range"))
}
fn row_time(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<u64> {
    u64::try_from(row.get::<_, i64>(index)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Integer,
            Box::new(error),
        )
    })
}
impl PlanStore {
    pub fn open(data_dir: &Path, create: bool) -> Result<Self> {
        let path = weka_security::child(data_dir, Path::new("agent-plans.sqlite"))?;
        if !path.exists() {
            if !create {
                return Err(Error::new("plan_missing", "No plan coordination store"));
            }
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(file) => file.sync_all()?,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        weka_security::no_symlinks(&path)?;
        let mut connection =
            Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
                .map_err(db)?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(db)?;
        connection
            .execute_batch("PRAGMA synchronous=FULL;")
            .map_err(db)?;
        let tx = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db)?;
        let version: u32 = tx
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db)?;
        if version == 0 && create {
            let tables: u32 = tx
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='table'",
                    [],
                    |r| r.get(0),
                )
                .map_err(db)?;
            if tables != 0 {
                return Err(Error::new("schema_unknown", "Unknown plan store refused"));
            }
            tx.execute_batch("CREATE TABLE plans(id TEXT PRIMARY KEY,body TEXT NOT NULL,digest TEXT NOT NULL,status TEXT NOT NULL,created INTEGER NOT NULL,expires INTEGER NOT NULL,approved_digest TEXT,approved_at INTEGER,result TEXT); PRAGMA user_version=2;").map_err(db)?;
        } else if version != 2 {
            return Err(Error::new(
                "schema_unsupported",
                "Unsupported coordination schema",
            ));
        }
        tx.commit().map_err(db)?;
        Ok(Self(connection))
    }
    pub fn insert(&self, id: &str, body: &str, expires: u64) -> Result<()> {
        weka_core::valid_id(id)?;
        if body.len() > 1024 * 1024 {
            return Err(Error::new("plan_limit", "Plan exceeds one MiB"));
        }
        let now = weka_core::now_ms()?;
        if expires <= now || expires.saturating_sub(now) > 120_000 {
            return Err(Error::new("plan_expired", "Plan lifetime invalid"));
        }
        let count = self.0.execute("INSERT INTO plans(id,body,digest,status,created,expires) SELECT ?1,?2,?3,'pending',?4,?5 WHERE (SELECT count(*) FROM plans)<10000 AND (SELECT count(*) FROM plans WHERE status IN ('pending','approved','claimed'))<128 AND (SELECT COALESCE(SUM(length(CAST(body AS BLOB))+COALESCE(length(CAST(result AS BLOB)),0)),0) FROM plans)+length(CAST(?2 AS BLOB))<=67108864",params![id,body,hash(id,body,now,expires),sql_time(now)?,sql_time(expires)?]).map_err(db)?;
        if count != 1 {
            return Err(Error::new(
                "plan_limit",
                "Coordination history limit reached; no automatic cleanup",
            ));
        }
        Ok(())
    }
    pub fn get(&self, id: &str) -> Result<PlanRecord> {
        weka_core::valid_id(id)?;
        let row = self
            .0
            .query_row(
                "SELECT id,body,digest,status,created,expires,result FROM plans WHERE id=?1",
                [id],
                |r| {
                    Ok(PlanRecord {
                        id: r.get(0)?,
                        body: r.get(1)?,
                        digest: r.get(2)?,
                        status: r.get(3)?,
                        created_at_ms: row_time(r, 4)?,
                        expires_at_ms: row_time(r, 5)?,
                        result: r.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::new("plan_missing", "Unknown plan"))?;
        if hash(&row.id, &row.body, row.created_at_ms, row.expires_at_ms) != row.digest {
            return Err(Error::new("plan_changed", "Stored plan digest mismatch"));
        }
        Ok(row)
    }
    pub fn approve(&self, id: &str, reviewed_digest: &str) -> Result<()> {
        let row = self.get(id)?;
        if row.digest != reviewed_digest {
            return Err(Error::new("plan_changed", "Reviewed plan changed"));
        }
        let now = weka_core::now_ms()?;
        let changed = self.0.execute("UPDATE plans SET status='approved',approved_digest=digest,approved_at=?1 WHERE id=?2 AND status='pending' AND digest=?3 AND created<=?1 AND expires>?1",params![sql_time(now)?,id,reviewed_digest]).map_err(db)?;
        if changed != 1 {
            return Err(Error::new(
                "plan_not_pending",
                "Plan expired or no longer pending",
            ));
        }
        Ok(())
    }
    pub fn claim(&self, id: &str, expected_digest: &str) -> Result<()> {
        self.claim_at(id, expected_digest, weka_core::now_ms()?)
    }
    fn claim_at(&self, id: &str, expected_digest: &str, now: u64) -> Result<()> {
        let row = self.get(id)?;
        if row.digest != expected_digest {
            return Err(Error::new("plan_changed", "Approved plan changed"));
        }
        if now < row.created_at_ms || now >= row.expires_at_ms {
            return Err(Error::new("plan_expired", "Plan has expired"));
        }
        let changed = self.0.execute("UPDATE plans SET status='claimed' WHERE id=?1 AND status='approved' AND digest=?2 AND approved_digest=digest AND approved_at>=created AND approved_at<=?3 AND expires>?3",params![id,expected_digest,sql_time(now)?]).map_err(db)?;
        if changed != 1 {
            return Err(Error::new(
                "approval_required",
                "Independent approval absent, consumed, or plan already claimed",
            ));
        }
        Ok(())
    }
    pub fn finish(&self, id: &str, status: &str, result: &str) -> Result<()> {
        if !["completed", "partial", "failed"].contains(&status) || result.len() > 256 * 1024 {
            return Err(Error::new("invalid_data", "Invalid plan result"));
        }
        if self
            .0
            .execute(
                "UPDATE plans SET status=?1,result=?2 WHERE id=?3 AND status='claimed' AND (SELECT COALESCE(SUM(length(CAST(body AS BLOB))+COALESCE(length(CAST(result AS BLOB)),0)),0) FROM plans)+length(CAST(?2 AS BLOB))<=67108864",
                params![status, result, id],
            )
            .map_err(db)?
            != 1
        {
            return Err(Error::new("plan_state", "Claimed plan missing"));
        }
        Ok(())
    }
    pub fn reject(&self, id: &str) -> Result<()> {
        weka_core::valid_id(id)?;
        if self.0.execute("UPDATE plans SET status='rejected' WHERE id=?1 AND status IN ('pending','approved')",[id]).map_err(db)?!=1 { return Err(Error::new("plan_state","Plan is not rejectable")); }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};
    fn root() -> std::path::PathBuf {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.weka-test-runs")
            .canonicalize()
            .unwrap();
        let root = parent.join(format!("plans-{}", weka_core::id()));
        std::fs::create_dir(&root).unwrap();
        root
    }
    #[test]
    fn approval_and_claim_are_single_use_across_connections() {
        let root = root();
        let store = PlanStore::open(&root, true).unwrap();
        let id = weka_core::id();
        store
            .insert(&id, "{}", weka_core::now_ms().unwrap() + 120_000)
            .unwrap();
        let digest = store.get(&id).unwrap().digest;
        assert!(store.claim(&id, &digest).is_err());
        for approve in [true, false] {
            let barrier = Arc::new(Barrier::new(2));
            let threads: Vec<_> = (0..2)
                .map(|_| {
                    let root = root.clone();
                    let id = id.clone();
                    let digest = digest.clone();
                    let barrier = barrier.clone();
                    std::thread::spawn(move || {
                        let store = PlanStore::open(&root, false).unwrap();
                        barrier.wait();
                        if approve {
                            store.approve(&id, &digest).is_ok()
                        } else {
                            store.claim(&id, &digest).is_ok()
                        }
                    })
                })
                .collect();
            let successes = threads
                .into_iter()
                .map(|t| t.join().unwrap())
                .filter(|success| *success)
                .count();
            assert_eq!(
                successes, 1,
                "Exactly one concurrent state transition must win"
            );
        }
        assert_eq!(store.get(&id).unwrap().status, "claimed");
        store.finish(&id, "completed", "{}").unwrap();
        assert!(store.claim(&id, &digest).is_err());
        assert!(store.finish(&id, "completed", "{}").is_err());
    }
    #[test]
    fn tampering_expiration_and_rejection_never_authorize() {
        let root = root();
        let store = PlanStore::open(&root, true).unwrap();
        let id = weka_core::id();
        store
            .insert(&id, "{}", weka_core::now_ms().unwrap() + 120_000)
            .unwrap();
        assert_eq!(
            store
                .approve(&id, "not-the-reviewed-digest")
                .unwrap_err()
                .code,
            "plan_changed"
        );
        let digest = store.get(&id).unwrap().digest;
        store.approve(&id, &digest).unwrap();
        store.reject(&id).unwrap();
        assert!(store.claim(&id, &digest).is_err());
        let id = weka_core::id();
        store
            .insert(&id, "{}", weka_core::now_ms().unwrap() + 120_000)
            .unwrap();
        let digest = store.get(&id).unwrap().digest;
        store.approve(&id, &digest).unwrap();
        store
            .0
            .execute("UPDATE plans SET expires=0 WHERE id=?1", [&id])
            .unwrap();
        assert_eq!(store.claim(&id, &digest).unwrap_err().code, "plan_changed");
        store
            .0
            .execute("UPDATE plans SET body='changed' WHERE id=?1", [&id])
            .unwrap();
        assert_eq!(store.get(&id).err().unwrap().code, "plan_changed");
    }
    #[test]
    fn an_unchanged_approved_plan_expires_and_rejects_backwards_clock() {
        let root = root();
        let store = PlanStore::open(&root, true).unwrap();
        let id = weka_core::id();
        store
            .insert(&id, "{}", weka_core::now_ms().unwrap() + 120_000)
            .unwrap();
        let row = store.get(&id).unwrap();
        store.approve(&id, &row.digest).unwrap();
        assert_eq!(
            store
                .claim_at(&id, &row.digest, row.expires_at_ms)
                .unwrap_err()
                .code,
            "plan_expired"
        );
        assert_eq!(
            store
                .claim_at(&id, &row.digest, row.created_at_ms - 1)
                .unwrap_err()
                .code,
            "plan_expired"
        );
        assert_eq!(store.get(&id).unwrap().status, "approved");
    }
    #[test]
    fn lost_final_ack_stays_claimed_and_never_reauthorizes() {
        let root = root();
        let store = PlanStore::open(&root, true).unwrap();
        let id = weka_core::id();
        store
            .insert(&id, "{}", weka_core::now_ms().unwrap() + 120_000)
            .unwrap();
        let digest = store.get(&id).unwrap().digest;
        store.approve(&id, &digest).unwrap();
        store.claim(&id, &digest).unwrap();
        store.0.execute_batch("CREATE TRIGGER fixture_final_failure BEFORE UPDATE ON plans WHEN NEW.status='completed' BEGIN SELECT RAISE(ABORT,'injected final coordination write failure'); END;").unwrap();
        assert!(
            store
                .finish(&id, "completed", "{\"artifact_exists\":true}")
                .is_err()
        );
        let reopened = PlanStore::open(&root, false).unwrap();
        let row = reopened.get(&id).unwrap();
        assert_eq!(row.status, "claimed");
        assert!(row.result.is_none());
        assert_eq!(
            reopened.claim(&id, &digest).unwrap_err().code,
            "approval_required"
        );
    }
}
