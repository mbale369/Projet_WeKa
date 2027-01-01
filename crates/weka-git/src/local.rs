//! Local "GitHub-like" operations, each run only after the person confirms it:
//! turn a folder into a repository, record a version, browse the history.
//! Still no remote, no hook, no force and no change to existing commits.
use crate::{Git, validate_oid};
use serde::Serialize;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};
use weka_core::{Change, Error, GitEngine, Result};

/// Folders that tools rebuild by themselves; left out of a new repository.
const REBUILDABLE: [&str; 5] = ["node_modules", ".venv", "venv", "__pycache__", ".pio"];
const MAX_FILES: usize = 100_000;
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderCensus {
    pub files: usize,
    pub bytes: u64,
    pub ignored: Vec<PathBuf>,
    pub sensitive: Vec<PathBuf>,
}
/// What the project's own `.gitignore` keeps out of every Git version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    pub total: usize,
    pub bytes: u64,
    /// The first ones, a folder counting as one.
    pub paths: Vec<PathBuf>,
}
#[derive(Debug, Clone, Serialize)]
pub struct Commit {
    pub id: String,
    pub author: String,
    pub created_at_ms: u64,
    pub message: String,
}
/// Names that usually hold passwords or keys. A hint, not a content scan.
pub fn looks_sensitive(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(OsStr::to_str) else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    if [".example", ".sample", ".template", ".pub"]
        .iter()
        .any(|end| name.ends_with(end))
    {
        return false;
    }
    name == ".env"
        || name.starts_with(".env.")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("credentials")
        || name.starts_with("secrets.")
        || [".pem", ".key", ".p12", ".pfx", ".kdbx"]
            .iter()
            .any(|end| name.ends_with(end))
}
fn message(text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.len() > 1024 || text.contains('\0') {
        return Err(Error::new(
            "invalid_message",
            "Describe the version in 1..1024 bytes",
        ));
    }
    Ok(format!("--message={text}"))
}
impl Git {
    /// True for an ordinary folder, or a repository that has no commit yet.
    pub fn needs_first_version(&self, path: &Path) -> Result<bool> {
        let path = weka_security::no_symlinks(path)?;
        if !path.is_dir() {
            return Err(Error::new("folder_missing", "Choose an existing folder"));
        }
        self.guard_source(&path)?;
        let Ok(top) = self.text(&path, &["rev-parse", "--show-toplevel"]) else {
            if path.join(".git").symlink_metadata().is_ok() {
                return Err(Error::new("git_failed", "Existing .git is not readable"));
            }
            return Ok(true);
        };
        if Path::new(&top).canonicalize()? != path {
            // A folder its parent repository ignores is independent from it.
            if self
                .run(
                    &path,
                    &["check-ignore".as_ref(), "-q".as_ref(), path.as_os_str()],
                )
                .is_ok()
            {
                return Ok(true);
            }
            return Err(Error::new("git_root", "Select repository root"));
        }
        Ok(self
            .text(&path, &["rev-parse", "--verify", "HEAD^{commit}"])
            .is_err())
    }
    pub fn census(&self, path: &Path) -> Result<FolderCensus> {
        let root = weka_security::no_symlinks(path)?;
        let mut census = FolderCensus {
            files: 0,
            bytes: 0,
            ignored: Vec::new(),
            sensitive: Vec::new(),
        };
        let mut pending = vec![root.clone()];
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(&directory)? {
                let entry = entry?;
                let path = entry.path();
                let relative = path.strip_prefix(&root).unwrap_or(&path).to_owned();
                if entry.file_name() == ".git" {
                    if directory == root {
                        continue;
                    }
                    return Err(Error::new(
                        "nested_repository",
                        "A subfolder is already its own repository",
                    ));
                }
                if entry.file_type()?.is_dir() {
                    if REBUILDABLE.iter().any(|name| entry.file_name() == *name) {
                        if census.ignored.len() < 100 {
                            census.ignored.push(relative);
                        }
                    } else {
                        pending.push(path);
                    }
                    continue;
                }
                census.files += 1;
                census.bytes = census.bytes.saturating_add(entry.metadata()?.len());
                if looks_sensitive(&relative) && census.sensitive.len() < 100 {
                    census.sensitive.push(relative);
                }
                if census.files > MAX_FILES || census.bytes > MAX_BYTES {
                    return Err(Error::new(
                        "folder_limit",
                        "Folder exceeds 100000 files or 2 GiB",
                    ));
                }
            }
        }
        census.ignored.sort();
        census.sensitive.sort();
        if census.files == 0 {
            return Err(Error::new(
                "folder_empty",
                "The folder has no file to record",
            ));
        }
        Ok(census)
    }
    /// Asks Git itself, so the answer is what recording will really do. Folders
    /// that tools rebuild are not repeated here.
    pub fn left_out(&self, path: &Path) -> Result<LeftOut> {
        let root = weka_security::no_symlinks(path)?;
        self.guard_source(&root)?;
        let list = [
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ]
        .map(OsStr::new);
        let bytes = if root.join(".git").symlink_metadata().is_ok() {
            self.run_for(&root, &list, 120)?
        } else {
            // A preview writes nothing in the project: Git gets an empty
            // repository elsewhere, removed right after.
            let scratch = std::env::temp_dir().join(format!("weka-{}", weka_core::id()));
            let scratch = weka_security::create_private_directories(&scratch)?;
            let answer = self
                .text(&scratch, &["init", "--bare", "--template=", "."])
                .and_then(|_| {
                    let mut args = vec![OsStr::new("--git-dir"), scratch.as_os_str()];
                    args.extend([OsStr::new("--work-tree"), root.as_os_str()]);
                    args.extend(list);
                    self.run_for(&root, &args, 120)
                });
            let _ = std::fs::remove_dir_all(&scratch);
            answer?
        };
        let mut out = LeftOut {
            total: 0,
            bytes: 0,
            paths: Vec::new(),
        };
        let mut entries = bytes
            .split(|b| *b == 0)
            .filter(|entry| !entry.is_empty())
            .map(|entry| crate::decode_relative(entry.strip_suffix(b"/").unwrap_or(entry)))
            .collect::<Result<Vec<_>>>()?;
        // Git may list a folder and its files again: a folder counts once.
        entries.sort();
        entries.dedup_by(|next, kept| next.starts_with(kept));
        for relative in entries {
            let name = relative.file_name().unwrap_or_default();
            if REBUILDABLE.iter().any(|known| name == *known) {
                continue;
            }
            let full = root.join(&relative);
            out.total += 1;
            out.bytes = out.bytes.saturating_add(match full.symlink_metadata() {
                Ok(meta) if meta.is_dir() => crate::stored_bytes(&full),
                Ok(meta) => meta.len(),
                Err(_) => 0,
            });
            if out.paths.len() < 100 {
                out.paths.push(relative);
            }
        }
        Ok(out)
    }
    pub fn create_repository(&self, path: &Path, text: &str) -> Result<String> {
        let message = message(text)?;
        if !self.needs_first_version(path)? {
            return Err(Error::new("source_changed", "Repository already exists"));
        }
        let bytes = self.census(path)?.bytes;
        if path.join(".git").symlink_metadata().is_err() {
            self.text(path, &["init", "--initial-branch=main", "--template="])?;
        }
        // Kept in .git so that no file is added among the person's own files.
        let exclude = weka_security::child(path, Path::new(".git/info/exclude"))?;
        std::fs::create_dir_all(path.join(".git/info"))?;
        if !exclude.exists() {
            let lines = REBUILDABLE.map(|name| format!("{name}/\n")).concat();
            std::fs::write(exclude, lines)?;
        }
        self.record(path, &message, bytes)
    }
    /// Identity of the pending changes, compared again just before recording.
    pub fn pending_stamp(&self, path: &Path, head: &str, changes: &[Change]) -> Result<String> {
        let mut rows = Vec::with_capacity(changes.len());
        for change in changes {
            let meta = path.join(&change.path).symlink_metadata().ok();
            let modified = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos().to_string());
            rows.push((
                &change.kind,
                change.path.to_string_lossy(),
                meta.map(|m| m.len()),
                modified,
            ));
        }
        Ok(serde_json::to_string(&(head, rows))?)
    }
    pub fn commit_all(&self, path: &Path, text: &str) -> Result<String> {
        let message = message(text)?;
        let before = self.inspect(path)?;
        if before.changes.is_empty() {
            return Err(Error::new("nothing_to_record", "No change to record"));
        }
        let sizes = before.changes.iter().filter_map(|change| {
            let meta = path.join(&change.path).symlink_metadata();
            meta.ok().map(|m| m.len())
        });
        self.record(path, &message, sizes.sum())
    }
    fn record(&self, path: &Path, message: &str, bytes: u64) -> Result<String> {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut commit = Vec::new();
        for (key, fallback) in [
            ("user.name", "WeKa (local)"),
            ("user.email", "weka@localhost"),
        ] {
            if self
                .text(path, &["config", "--local", "--get", key])
                .map_or(true, |v| v.trim().is_empty())
            {
                commit.extend(args(&["-c", &format!("{key}={fallback}")]));
            }
        }
        commit.extend(args(&["commit", "--quiet", "--no-verify", message]));
        for command in [
            args(&["-c", "core.fsyncMethod=batch", "add", "--all"]),
            commit,
        ] {
            let command = command.iter().map(OsStr::new).collect::<Vec<_>>();
            self.run_for(path, &command, crate::transfer_seconds(bytes))?;
        }
        self.text(path, &["rev-parse", "--verify", "HEAD^{commit}"])
    }
    pub fn history(&self, path: &Path, limit: usize) -> Result<Vec<Commit>> {
        self.guard_source(path)?;
        let bytes = self.run(
            path,
            &[
                "-c".as_ref(),
                "log.showSignature=false".as_ref(),
                "log".as_ref(),
                "-z".as_ref(),
                "--format=%H%x1f%an%x1f%ct%x1f%s".as_ref(),
                format!("--max-count={}", limit.clamp(1, 100)).as_ref(),
                "HEAD".as_ref(),
            ],
        )?;
        String::from_utf8_lossy(&bytes)
            .split('\0')
            .filter(|row| !row.trim().is_empty())
            .map(|row| {
                let mut fields = row.splitn(4, '\u{1f}');
                let mut next = || fields.next().unwrap_or_default().to_owned();
                let (id, author, seconds, message) = (next(), next(), next(), next());
                validate_oid(&id)?;
                let seconds: u64 = seconds
                    .parse()
                    .map_err(|_| Error::new("git_parse", "Invalid commit date"))?;
                Ok(Commit {
                    id,
                    author,
                    created_at_ms: seconds.saturating_mul(1000),
                    message,
                })
            })
            .collect()
    }
    pub fn show_commit(&self, path: &Path, id: &str) -> Result<String> {
        validate_oid(id)?;
        self.guard_source(path)?;
        let text = self.run(
            path,
            &[
                "-c".as_ref(),
                "log.showSignature=false".as_ref(),
                "show".as_ref(),
                "--no-ext-diff".as_ref(),
                "--no-textconv".as_ref(),
                "--format=".as_ref(),
                "--stat".as_ref(),
                "--patch".as_ref(),
                id.as_ref(),
                "--".as_ref(),
            ],
        )?;
        Ok(preview(text))
    }
    /// Text of the first README recorded at the root, if there is one.
    pub fn readme(&self, path: &Path, files: &[PathBuf]) -> Option<String> {
        let name = files.iter().find(|file| {
            file.to_str().is_some_and(|f| {
                ["readme.md", "readme.txt", "readme"].contains(&f.to_ascii_lowercase().as_str())
            })
        })?;
        self.guard_source(path).ok()?;
        let object = format!("HEAD:{}", name.to_str()?);
        let text = self.run(path, &["show".as_ref(), object.as_ref()]).ok()?;
        Some(preview(text))
    }
}
/// Readable beginning of a long text; the cut is announced, never hidden.
fn preview(mut bytes: Vec<u8>) -> String {
    const LIMIT: usize = 128 * 1024;
    let cut = bytes.len() > LIMIT;
    bytes.truncate(LIMIT);
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if cut {
        text.push_str("\n[…]");
    }
    text
}
