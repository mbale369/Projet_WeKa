//! Transactional local catalogue. No source/vault secrets stored.
mod plans;
mod recovery;
pub use plans::{PlanRecord, PlanStore};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::{path::Path, time::Duration};
use weka_core::{Catalog, Error, Job, Project, Result, Vault, Version};

fn db(_: rusqlite::Error) -> Error {
    Error::new("database", "Catalogue operation failed")
}
pub struct Database {
    connection: Connection,
}
impl Database {
    /// Existing catalogues only: no creation, migration or writable connection.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        if !path.is_absolute() {
            return Err(Error::new("unsafe_path", "Absolute catalogue required"));
        }
        weka_security::no_symlinks(path)?;
        if !path.metadata()?.is_file() {
            return Err(Error::new("unsafe_path", "Regular catalogue file required"));
        }
        let connection =
            Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(db)?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(db)?;
        let version: u32 = connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db)?;
        if !matches!(version, 1..=3) {
            return Err(Error::new(
                "schema_unsupported",
                "Existing supported catalogue required",
            ));
        }
        Ok(Self { connection })
    }

    /// Omit potentially large source indexes before crossing an agent boundary.
    pub fn job_summary(&self, id: &str) -> Result<Job> {
        weka_core::valid_id(id)?;
        self.one(
            "SELECT json_remove(payload,'$.version.source_stamp.entries') FROM jobs WHERE id=?1",
            id,
        )
    }

    pub fn preferences(&self) -> Result<serde_json::Value> {
        let text: Option<String> = self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key='desktop_preferences'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(db)?;
        match text {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => Ok(serde_json::json!({"language":"auto","theme":"auto","compact":false})),
        }
    }
    pub fn save_preferences(&mut self, value: &serde_json::Value) -> Result<()> {
        self.connection.execute("INSERT INTO settings VALUES('desktop_preferences',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[value.to_string()]).map_err(db)?;
        Ok(())
    }
    pub fn latest_versions(&self) -> Result<Vec<Version>> {
        self.all("SELECT json_remove(v.payload,'$.source_stamp.entries') FROM versions v JOIN (SELECT project_id,vault_id,MAX(rowid) AS rid FROM versions GROUP BY project_id,vault_id) x ON v.rowid=x.rid ORDER BY v.rowid DESC LIMIT 1000", &[])
    }
    pub fn open(path: &Path) -> Result<Self> {
        let parent = path
            .parent()
            .ok_or_else(|| Error::new("unsafe_path", "Catalogue requires parent directory"))?;
        let name = path
            .file_name()
            .ok_or_else(|| Error::new("unsafe_path", "Catalogue filename required"))?;
        let safe = weka_security::child(parent, Path::new(name))?;
        let path = safe.as_path();
        let mut connection = Connection::open(path).map_err(db)?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(db)?;
        connection
            .execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
            .map_err(db)?;
        let version: u32 = connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db)?;
        if version > 3 {
            return Err(Error::new(
                "schema_newer",
                "Catalogue schema newer than application",
            ));
        }
        if version == 0 {
            // Existing databases are backed up with SQLite's backup API, not a file copy.
            let tables: u32 = connection
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='table'",
                    [],
                    |r| r.get(0),
                )
                .map_err(db)?;
            if tables > 0 {
                let backup =
                    path.with_extension(format!("pre-migration-{}.sqlite", weka_core::id()));
                connection
                    .backup(rusqlite::MAIN_DB, backup, rusqlite::backup::NO_PROGRESS)
                    .map_err(db)?;
                return Err(Error::new(
                    "schema_unknown",
                    "Unknown existing catalogue backed up, migration refused",
                ));
            }
            let tx = connection.transaction().map_err(db)?;
            tx.execute_batch("CREATE TABLE projects(id TEXT PRIMARY KEY, path TEXT NOT NULL UNIQUE, payload TEXT NOT NULL);
                CREATE TABLE vaults(id TEXT PRIMARY KEY, path TEXT NOT NULL UNIQUE, payload TEXT NOT NULL);
                CREATE TABLE versions(id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id), vault_id TEXT NOT NULL REFERENCES vaults(id), payload TEXT NOT NULL);
                CREATE TABLE jobs(id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id), payload TEXT NOT NULL);
                CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
                CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
                INSERT INTO schema_migrations VALUES(1, strftime('%Y-%m-%dT%H:%M:%fZ','now'));
                CREATE INDEX versions_project ON versions(project_id);
                PRAGMA user_version=1;").map_err(db)?;
            tx.commit().map_err(db)?;
        }
        Ok(Self { connection })
    }
    /// Follows a disk already recognized by its signature to its current mount.
    pub fn relocate_vault(&self, v: &Vault) -> Result<()> {
        let path = v
            .path
            .to_str()
            .ok_or_else(|| Error::new("path_encoding", "UTF-8 root required"))?;
        let affected = self
            .connection
            .execute(
                "UPDATE vaults SET path=?1, payload=?2 WHERE id=?3",
                params![path, json(v)?, v.id],
            )
            .map_err(db)?;
        if affected != 1 {
            return Err(Error::new("not_found", "Vault missing from catalogue"));
        }
        Ok(())
    }
    fn all<T: DeserializeOwned>(
        &self,
        query: &str,
        args: &[&dyn rusqlite::ToSql],
    ) -> Result<Vec<T>> {
        let mut statement = self.connection.prepare(query).map_err(db)?;
        let rows = statement
            .query_map(args, |r| r.get::<_, String>(0))
            .map_err(db)?;
        rows.map(|row| Ok(serde_json::from_str(&row.map_err(db)?)?))
            .collect()
    }
    fn one<T: DeserializeOwned>(&self, query: &str, id: &str) -> Result<T> {
        self.all(query, &[&id])?
            .into_iter()
            .next()
            .ok_or_else(|| Error::new("not_found", "Catalogue entry not found"))
    }
}
fn json(value: &impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

impl Catalog for Database {
    fn ensure_smart_schema(&mut self, approved: bool) -> Result<()> {
        let version: u32 = self
            .connection
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(db)?;
        if matches!(version, 2 | 3) {
            return Ok(());
        }
        if !approved {
            return Err(Error::new(
                "schema_upgrade_confirmation",
                "Smart Storage format upgrade requires confirmation",
            ));
        }
        let path = self
            .connection
            .path()
            .ok_or_else(|| Error::new("database", "File catalogue required"))?;
        let backup =
            Path::new(path).with_extension(format!("pre-smart-storage-{}.sqlite", weka_core::id()));
        self.connection
            .backup(rusqlite::MAIN_DB, backup, rusqlite::backup::NO_PROGRESS)
            .map_err(db)?;
        let tx = self.connection.transaction().map_err(db)?;
        tx.execute_batch("INSERT OR IGNORE INTO schema_migrations VALUES(2,strftime('%Y-%m-%dT%H:%M:%fZ','now')); PRAGMA user_version=2;").map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(())
    }
    fn add_project(&mut self, p: &Project) -> Result<()> {
        let affected = self
            .connection
            .execute(
                "INSERT INTO projects SELECT ?1,?2,?3 WHERE (SELECT COUNT(*) FROM projects)<1000",
                params![
                    p.id,
                    p.path.to_str().ok_or_else(|| Error::new(
                        "path_encoding",
                        "Catalogue requires UTF-8 project roots"
                    ))?,
                    json(p)?
                ],
            )
            .map_err(db)?;
        if affected != 1 {
            return Err(Error::new(
                "catalog_limit",
                "Project catalogue limit reached",
            ));
        }
        Ok(())
    }
    fn projects(&self) -> Result<Vec<Project>> {
        Ok(self
            .all_projects()?
            .into_iter()
            .filter(|p| !p.archived)
            .collect())
    }
    fn all_projects(&self) -> Result<Vec<Project>> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0))
            .map_err(db)?;
        if count > 1000 {
            return Err(Error::new(
                "catalog_limit",
                "Catalogue requires pagination beyond 1000 projects",
            ));
        }
        self.all("SELECT payload FROM projects ORDER BY id LIMIT 1000", &[])
    }
    fn update_project(&mut self, p: &Project) -> Result<()> {
        let affected = self
            .connection
            .execute(
                "UPDATE projects SET payload=?1 WHERE id=?2 AND path=?3",
                params![
                    json(p)?,
                    p.id,
                    p.path
                        .to_str()
                        .ok_or_else(|| Error::new("path_encoding", "UTF-8 root required"))?
                ],
            )
            .map_err(db)?;
        if affected != 1 {
            return Err(Error::new("not_found", "Project identity changed"));
        }
        Ok(())
    }
    fn vaults(&self) -> Result<Vec<Vault>> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM vaults", [], |r| r.get(0))
            .map_err(db)?;
        if count > 1000 {
            return Err(Error::new(
                "catalog_limit",
                "Vault catalogue requires pagination",
            ));
        }
        self.all("SELECT payload FROM vaults ORDER BY id LIMIT 1000", &[])
    }
    fn project(&self, id: &str) -> Result<Project> {
        self.one("SELECT payload FROM projects WHERE id=?1", id)
    }
    fn add_vault(&mut self, v: &Vault) -> Result<()> {
        let affected = self
            .connection
            .execute(
                "INSERT INTO vaults SELECT ?1,?2,?3 WHERE (SELECT COUNT(*) FROM vaults)<1000",
                params![
                    v.id,
                    v.path
                        .to_str()
                        .ok_or_else(|| Error::new("path_encoding", "UTF-8 root required"))?,
                    json(v)?
                ],
            )
            .map_err(db)?;
        if affected != 1 {
            return Err(Error::new("catalog_limit", "Vault catalogue limit reached"));
        }
        Ok(())
    }
    fn vault(&self, id: &str) -> Result<Vault> {
        self.one("SELECT payload FROM vaults WHERE id=?1", id)
    }
    fn jobs(&self) -> Result<Vec<Job>> {
        self.all(
            "SELECT json_remove(payload,'$.version.source_stamp.entries') FROM jobs ORDER BY rowid DESC LIMIT 1000",
            &[],
        )
    }
    fn job(&self, id: &str) -> Result<Job> {
        self.one("SELECT payload FROM jobs WHERE id=?1", id)
    }
    fn save_job(&mut self, j: &Job) -> Result<()> {
        self.connection.execute("INSERT INTO jobs VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload", params![j.id, j.version.project_id, json(j)?]).map_err(db)?;
        Ok(())
    }
    fn finish(&mut self, j: &Job) -> Result<()> {
        if !j.state.is_verified() {
            return Err(Error::new("unverified", "Cannot finalize partial job"));
        }
        let tx = self.connection.transaction().map_err(db)?;
        tx.execute(
            "INSERT INTO versions VALUES(?1,?2,?3,?4)",
            params![
                j.version.id,
                j.version.project_id,
                j.version.vault_id,
                json(&j.version)?
            ],
        )
        .map_err(db)?;
        let affected = tx
            .execute(
                "UPDATE jobs SET payload=?1 WHERE id=?2",
                params![json(j)?, j.id],
            )
            .map_err(db)?;
        if affected != 1 {
            return Err(Error::new("not_found", "Journal job missing"));
        }
        tx.commit().map_err(db)?;
        Ok(())
    }
    fn versions(&self, project: &str) -> Result<Vec<Version>> {
        self.all(
            "SELECT json_remove(payload,'$.source_stamp.entries') FROM versions WHERE project_id=?1 ORDER BY rowid DESC LIMIT 1000",
            &[&project],
        )
    }
    fn version(&self, id: &str) -> Result<Version> {
        self.one("SELECT payload FROM versions WHERE id=?1", id)
    }
}

#[cfg(test)]
mod read_only_tests {
    use super::*;

    #[test]
    fn existing_catalogue_is_readable_but_mutation_and_creation_are_refused() {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.weka-test-runs")
            .canonicalize()
            .unwrap();
        let root = parent.join(format!("database-read-only-{}", weka_core::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("catalog.sqlite");
        {
            let mut db = Database::open(&path).unwrap();
            db.save_preferences(&serde_json::json!({"language":"fr"}))
                .unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        let mut reader = Database::open_read_only(&path).unwrap();
        assert_eq!(reader.preferences().unwrap()["language"], "fr");
        assert!(
            reader
                .save_preferences(&serde_json::json!({"language":"en"}))
                .is_err()
        );
        drop(reader);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let missing = root.join("not-created.sqlite");
        assert!(Database::open_read_only(&missing).is_err());
        assert!(!missing.exists());
    }
}
