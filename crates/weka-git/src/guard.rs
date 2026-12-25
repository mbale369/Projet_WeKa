//! Git can start programs named in a repository: hooks, filters, download
//! commands. Projects and disks are data, so such repositories are refused
//! before Git opens them for real work.
use crate::Git;
use std::path::Path;
use weka_core::{Error, Result};

/// Everything Git itself creates in the backup repositories made by WeKa.
const BACKUP_ENTRIES: [&str; 14] = [
    "HEAD",
    "FETCH_HEAD",
    "branches",
    "config",
    "description",
    "gc.log",
    "gc.pid",
    "hooks",
    "info",
    "logs",
    "objects",
    "packed-refs",
    "refs",
    "reftable",
];
const BACKUP_KEYS: [&str; 9] = [
    "core.bare",
    "core.filemode",
    "core.ignorecase",
    "core.logallrefupdates",
    "core.precomposeunicode",
    "core.repositoryformatversion",
    "core.symlinks",
    "extensions.objectformat",
    "extensions.refstorage",
];
fn refused(message: &'static str) -> Error {
    Error::new("unsafe_git_config", message)
}
impl Git {
    /// Names only: a huge value cannot hide a key, and any failure is a refusal.
    fn config_keys(&self, cwd: &Path, file: &[&str]) -> Result<Vec<String>> {
        let mut args = vec!["config"];
        args.extend(file);
        args.extend(["--list", "--name-only", "-z"]);
        let args = args.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>();
        Ok(self
            .run(cwd, &args)?
            .split(|b| *b == 0)
            .filter(|key| !key.is_empty())
            .map(|key| String::from_utf8_lossy(key).to_ascii_lowercase())
            .collect())
    }
    /// A project may keep its own settings, except those that start a program,
    /// send the backup elsewhere or point at another folder.
    pub(crate) fn guard_source(&self, source: &Path) -> Result<()> {
        if source.join(".git").symlink_metadata().is_err() {
            return Ok(()); // Ordinary folder: no configuration of its own.
        }
        for key in self.config_keys(source, &[])? {
            let section = key.split('.').next().unwrap_or_default();
            let name = key.rsplit('.').next().unwrap_or_default();
            if section == "filter" {
                return Err(Error::new(
                    "unsupported_filter",
                    "Configured Git filters can execute commands",
                ));
            }
            if ["hook", "url"].contains(&section)
                || section == "remote" && ["promisor", "partialclonefilter"].contains(&name)
                || [
                    "core.worktree",
                    "core.alternaterefscommand",
                    "extensions.partialclone",
                ]
                .contains(&key.as_str())
            {
                return Err(refused(
                    "Project configuration can start programs or redirect files",
                ));
            }
        }
        Ok(())
    }
    /// WeKa alone creates backup repositories, so anything unexpected is refused.
    pub(crate) fn guard_backup(&self, bare: &Path) -> Result<()> {
        for name in ["HEAD", "config", "objects", "refs"] {
            if bare.join(name).symlink_metadata().is_err() {
                return Err(Error::new("integrity", "Backup repository is incomplete"));
            }
        }
        for entry in std::fs::read_dir(bare)? {
            let entry = entry?;
            let name = entry.file_name();
            let known = name
                .to_str()
                .is_some_and(|n| BACKUP_ENTRIES.contains(&n) || n.ends_with(".lock"));
            let kind = entry.file_type()?;
            if !known || !(kind.is_file() || kind.is_dir()) {
                return Err(refused("Unexpected entry in the backup repository"));
            }
            if name == "hooks" && std::fs::read_dir(entry.path())?.next().is_some() {
                return Err(refused("The backup repository contains programs"));
            }
        }
        for name in [
            "info/grafts",
            "objects/info/alternates",
            "objects/info/http-alternates",
        ] {
            if bare.join(name).symlink_metadata().is_ok() {
                return Err(refused("The backup repository depends on another one"));
            }
        }
        let keys = self.config_keys(bare, &["--file", "config", "--no-includes"])?;
        if keys.iter().any(|key| !BACKUP_KEYS.contains(&key.as_str())) {
            return Err(refused("Unexpected setting in the backup repository"));
        }
        Ok(())
    }
}
