//! Git CLI adapter. No shell, remote edits or force-push; backups never commit.
//! Recording a version on explicit request lives in `local`.
mod guard;
pub mod local;
mod process;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::io::AsyncReadExt;
use weka_core::{Change, Error, GitEngine, Result, Scan, Version};

pub struct Git {
    binary: PathBuf,
}

impl Git {
    /// Explicit operator override or the qualified system location; never search PATH.
    pub fn installed() -> Result<Self> {
        #[cfg(target_os = "linux")]
        {
            Self::selected_binary(std::env::var_os("WEKA_GIT_BINARY").map(PathBuf::from))
        }
        #[cfg(all(
            feature = "native-candidates",
            any(target_os = "windows", target_os = "macos")
        ))]
        {
            let path=std::env::var_os("WEKA_GIT_BINARY").map(PathBuf::from).ok_or_else(||Error::new("git_missing","An explicit verified native Git path is required; no PATH search or installer is launched"))?;
            Self::new(path)
        }
        #[cfg(not(any(
            target_os = "linux",
            all(
                feature = "native-candidates",
                any(target_os = "windows", target_os = "macos")
            )
        )))]
        {
            Err(Error::new(
                "unsupported_platform",
                "Native Git selection is not qualified for this platform",
            ))
        }
    }
    #[cfg(target_os = "linux")]
    fn selected_binary(explicit: Option<PathBuf>) -> Result<Self> {
        Self::new(explicit.unwrap_or_else(|| PathBuf::from("/usr/bin/git")))
    }
    pub fn new(binary: PathBuf) -> Result<Self> {
        let binary = weka_security::no_symlinks(&binary)?;
        let metadata = binary.metadata()?;
        if !metadata.is_file() {
            return Err(Error::new(
                "unsafe_binary",
                "Executable must be a regular file",
            ));
        }
        #[cfg(windows)]
        if !binary
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
        {
            return Err(Error::new(
                "unsafe_binary",
                "Native Git must be an explicit executable, not a shell script",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = metadata.permissions().mode();
            if mode & 0o111 == 0 || mode & 0o022 != 0 {
                return Err(Error::new(
                    "unsafe_binary",
                    "Executable permissions are unsafe",
                ));
            }
        }
        Ok(Self { binary })
    }
    fn run(&self, cwd: &Path, args: &[&std::ffi::OsStr]) -> Result<Vec<u8>> {
        self.run_for(cwd, args, 20)
    }
    fn run_for(&self, cwd: &Path, args: &[&std::ffi::OsStr], seconds: u64) -> Result<Vec<u8>> {
        // Dedicated short-lived runtime bounds child lifetime and captured output.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let null_device = if cfg!(windows) { "NUL" } else { "/dev/null" };
        #[cfg(windows)]
        let system = weka_security::no_symlinks(&PathBuf::from(
            std::env::var_os("SystemRoot").ok_or_else(|| {
                Error::new("git_environment", "SystemRoot required for native Git")
            })?,
        ))?;
        #[cfg(windows)]
        let path = std::env::join_paths([
            self.binary
                .parent()
                .ok_or_else(|| Error::new("unsafe_binary", "Executable parent missing"))?
                .to_owned(),
            system.join("System32"),
        ])
        .map_err(|_| Error::new("git_environment", "Native search path could not be formed"))?;
        #[cfg(not(windows))]
        let path = std::ffi::OsString::from(if cfg!(target_os = "macos") {
            "/usr/bin:/bin:/usr/sbin:/sbin"
        } else {
            "/usr/bin:/bin"
        });
        runtime.block_on(async {
            let mut command = tokio::process::Command::new(&self.binary);
            command
                .current_dir(cwd)
                .env_clear()
                .env("PATH", &path)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", null_device)
                .env("GIT_TERMINAL_PROMPT", "0")
                .env("GIT_ALLOW_PROTOCOL", "file")
                .env("GIT_OPTIONAL_LOCKS", "0")
                .env("GIT_NO_LAZY_FETCH", "1")
                .env("GIT_ATTR_NOSYSTEM", "1")
                .env("LC_ALL", "C.UTF-8")
                .args([
                    "-c",
                    &format!("core.hooksPath={null_device}"),
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "maintenance.auto=false",
                    "-c",
                    "gc.auto=0",
                    "-c",
                    "protocol.ext.allow=never",
                    "-c",
                    "core.fsync=all",
                    "-c",
                    "core.fsyncMethod=fsync",
                ])
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            #[cfg(windows)]
            command.env("SystemRoot", &system).env("WINDIR", &system);
            let mut child = command.spawn()?;
            let output = child
                .stdout
                .take()
                .ok_or_else(|| Error::new("git_io", "Missing stdout pipe"))?;
            let errors = child
                .stderr
                .take()
                .ok_or_else(|| Error::new("git_io", "Missing stderr pipe"))?;
            let finished = tokio::time::timeout(Duration::from_secs(seconds), async {
                let stdout = async {
                    let mut bytes = Vec::new();
                    output
                        .take(8 * 1024 * 1024 + 1)
                        .read_to_end(&mut bytes)
                        .await?;
                    Ok::<_, std::io::Error>(bytes)
                };
                let stderr = async {
                    let mut bytes = Vec::new();
                    errors.take(64 * 1024).read_to_end(&mut bytes).await?;
                    Ok::<_, std::io::Error>(bytes)
                };
                tokio::try_join!(child.wait(), stdout, stderr)
            })
            .await;
            let Ok(finished) = finished else {
                process::stop(&mut child).await;
                return Err(Error::new("git_timeout", "Git exceeded its time limit"));
            };
            let (status, bytes, _) = finished?;
            if !status.success() {
                return Err(Error::new(
                    "git_failed",
                    "Git command failed; no raw stderr exposed",
                ));
            }
            if bytes.len() > 8 * 1024 * 1024 {
                return Err(Error::new("scan_limit", "Git output exceeds 8 MiB"));
            }
            Ok(bytes)
        })
    }
    fn text(&self, cwd: &Path, args: &[&str]) -> Result<String> {
        String::from_utf8(self.run(
            cwd,
            &args.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>(),
        )?)
        .map(|s| s.trim_end_matches('\n').to_owned())
        .map_err(|_| Error::new("git_encoding", "Invalid Git output"))
    }
}
/// Time allowed for work on a whole project: two minutes, plus what a very slow
/// disk needs (512 KiB/s). A memory card reached about 3.6 MiB/s in a real test.
fn transfer_seconds(bytes: u64) -> u64 {
    120 + bytes / (512 * 1024)
}
/// Size of Git's own storage, without following links. Unreadable parts count
/// for nothing: this only sets a time limit.
fn stored_bytes(root: &Path) -> u64 {
    let mut pending = vec![root.to_owned()];
    let mut total = 0u64;
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => pending.push(entry.path()),
                Ok(meta) => total = total.saturating_add(meta.len()),
                Err(_) => {}
            }
        }
    }
    total
}
pub fn parse_status(bytes: &[u8]) -> Result<Vec<Change>> {
    let mut records = bytes.split(|b| *b == 0).filter(|r| !r.is_empty());
    let mut out = Vec::new();
    while let Some(record) = records.next() {
        let (kind, path, previous) = match record.first() {
            Some(b'?') if record.len() >= 3 && record[1] == b' ' => ("added", &record[2..], None),
            Some(b'1') | Some(b'2') => {
                let split = if record[0] == b'1' { 8 } else { 9 };
                let fields = record.splitn(split + 1, |b| *b == b' ').collect::<Vec<_>>();
                if fields.len() != split + 1 {
                    return Err(Error::new("git_parse", "Invalid porcelain v2 record"));
                }
                let xy = fields[1];
                let kind = if xy.contains(&b'D') {
                    "deleted"
                } else if xy.contains(&b'A') {
                    "added"
                } else {
                    "modified"
                };
                let previous = if record[0] == b'2' {
                    Some(
                        records
                            .next()
                            .ok_or_else(|| Error::new("git_parse", "Missing rename source"))?,
                    )
                } else {
                    None
                };
                (kind, fields[split], previous)
            }
            Some(b'u') => return Err(Error::new("git_conflict", "Unmerged index")),
            Some(b'!') | Some(b'#') => continue,
            _ => return Err(Error::new("git_parse", "Unknown porcelain v2 record")),
        };
        fn decode_path(bytes: &[u8]) -> Result<PathBuf> {
            #[cfg(unix)]
            {
                use std::os::unix::ffi::OsStringExt;
                Ok(std::ffi::OsString::from_vec(bytes.to_vec()).into())
            }
            #[cfg(not(unix))]
            {
                Ok(PathBuf::from(std::str::from_utf8(bytes).map_err(|_| {
                    Error::new("path_encoding", "Unsupported filename")
                })?))
            }
        }
        let path = decode_path(path)?;
        weka_security::relative(&path)?;
        out.push(Change {
            kind: kind.into(),
            path,
            previous_path: previous.map(decode_path).transpose()?,
            size: None,
        });
        if out.len() > 100_000 {
            return Err(Error::new("scan_limit", "Too many changed files"));
        }
    }
    Ok(out)
}
impl GitEngine for Git {
    fn inspect(&self, source: &Path) -> Result<Scan> {
        let source = weka_security::no_symlinks(source)?;
        self.guard_source(&source)?;
        let top = self.text(&source, &["rev-parse", "--show-toplevel"])?;
        if Path::new(&top).canonicalize()? != source {
            return Err(Error::new("git_root", "Select repository root"));
        }
        // Hooks, LFS filters, submodules and in-progress operations are not silently backed up.
        for marker in [
            "MERGE_HEAD",
            "REBASE_HEAD",
            "CHERRY_PICK_HEAD",
            "rebase-merge",
            "rebase-apply",
        ] {
            let path = self.text(&source, &["rev-parse", "--git-path", marker])?;
            if source.join(path).exists() {
                return Err(Error::new("git_busy", "Git operation in progress"));
            }
        }
        if source.join(".gitmodules").exists() {
            return Err(Error::new(
                "unsupported_submodules",
                "Submodules require explicit inclusion policy",
            ));
        }
        let tracked = self.run(
            &source,
            &["ls-files".as_ref(), "--stage".as_ref(), "-z".as_ref()],
        )?;
        if tracked
            .split(|b| *b == 0)
            .any(|entry| entry.starts_with(b"160000 "))
        {
            return Err(Error::new(
                "unsupported_submodules",
                "Gitlink objects require an explicit submodule policy",
            ));
        }
        if self
            .text(
                &source,
                &[
                    "grep",
                    "-l",
                    "filter=lfs",
                    "--",
                    ".gitattributes",
                    ":(glob)**/.gitattributes",
                ],
            )
            .is_ok_and(|s| !s.is_empty())
        {
            return Err(Error::new(
                "unsupported_lfs",
                "Git LFS objects not included",
            ));
        }
        let head = self.text(&source, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        if !matches!(head.len(), 40 | 64) || !head.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::new("git_parse", "Invalid commit ID"));
        }
        let branch = self
            .text(&source, &["symbolic-ref", "--quiet", "--short", "HEAD"])
            .ok();
        let changes = parse_status(&self.run(
            &source,
            &[
                "status".as_ref(),
                "--porcelain=v2".as_ref(),
                "-z".as_ref(),
                "--untracked-files=all".as_ref(),
            ],
        )?)?;
        Ok(Scan {
            head,
            branch,
            changes,
        })
    }
    fn backup(&self, source: &Path, bare: &Path, v: &Version) -> Result<()> {
        self.guard_source(source)?;
        if !bare.exists() {
            let parent = bare
                .parent()
                .ok_or_else(|| Error::new("unsafe_path", "Missing parent"))?;
            self.run(
                parent,
                &[
                    "init".as_ref(),
                    "--bare".as_ref(),
                    "--template=".as_ref(),
                    bare.as_os_str(),
                ],
            )?;
        }
        // Before the push: Git would already run what a trapped disk contains.
        self.guard_backup(bare)?;
        let refspec = format!("{}:{}", v.git_commit_id, v.git_ref);
        let objects = source.join(self.text(source, &["rev-parse", "--git-path", "objects"])?);
        self.run_for(
            source,
            &[
                "push".as_ref(),
                "--no-verify".as_ref(),
                "--".as_ref(),
                bare.as_os_str(),
                refspec.as_ref(),
            ],
            transfer_seconds(stored_bytes(&objects)),
        )?;
        self.verify(bare, v)
    }
    fn verify(&self, bare: &Path, v: &Version) -> Result<()> {
        self.guard_backup(bare)?;
        weka_core::valid_id(&v.project_id)?;
        weka_core::valid_id(&v.id)?;
        if v.git_ref != format!("refs/heads/weka/{}", v.id) {
            return Err(Error::new("invalid_data", "Invalid immutable Git ref"));
        }
        let actual = self.text(bare, &["--git-dir=.", "rev-parse", "--verify", &v.git_ref])?;
        if actual != v.git_commit_id {
            return Err(Error::new("integrity", "Git commit identity mismatch"));
        }
        self.run_for(
            bare,
            &["--git-dir=.", "fsck", "--strict", "--no-reflogs"].map(std::ffi::OsStr::new),
            transfer_seconds(stored_bytes(&bare.join("objects"))),
        )?;
        Ok(())
    }
    fn restore(&self, bare: &Path, v: &Version, target: &Path) -> Result<()> {
        if target.symlink_metadata().is_ok() {
            return Err(Error::new("target_exists", "Target exists"));
        }
        self.guard_backup(bare)?;
        let parent = weka_security::no_symlinks(
            target
                .parent()
                .ok_or_else(|| Error::new("unsafe_path", "Target needs parent"))?,
        )?;
        let leaf = target
            .file_name()
            .ok_or_else(|| Error::new("unsafe_path", "Invalid target"))?;
        let target = weka_security::child(&parent, Path::new(leaf))?;
        // Reserve exclusively before invoking Git to avoid a clone-target overwrite race.
        std::fs::create_dir(&target)?;
        let seconds = transfer_seconds(stored_bytes(&bare.join("objects")));
        self.run_for(
            &parent,
            &[
                "clone".as_ref(),
                "--no-local".as_ref(),
                "--no-checkout".as_ref(),
                "--template=".as_ref(),
                "--".as_ref(),
                bare.as_os_str(),
                target.as_os_str(),
            ],
            seconds,
        )?;
        self.run_for(
            &target,
            &[
                "-c",
                "core.autocrlf=false",
                "checkout",
                "--detach",
                &v.git_commit_id,
            ]
            .map(std::ffi::OsStr::new),
            seconds,
        )?;
        Ok(())
    }
    fn tracked_files(&self, source: &Path) -> Result<Vec<PathBuf>> {
        self.inspect(source)?;
        let bytes = self.run(source, &["ls-files".as_ref(), "-z".as_ref()])?;
        bytes
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(decode_relative)
            .collect()
    }
    fn restore_metadata(&self, bare: &Path, version: &Version, target: &Path) -> Result<()> {
        self.verify(bare, version)?;
        let target = weka_security::no_symlinks(target)?;
        if target.join(".git").symlink_metadata().is_ok() {
            return Err(Error::new(
                "target_exists",
                "Git metadata target already exists",
            ));
        }
        self.text(&target, &["init", "--initial-branch=main", "--template="])?;
        self.run_for(
            &target,
            &[
                "fetch".as_ref(),
                "--no-tags".as_ref(),
                "--no-recurse-submodules".as_ref(),
                "--".as_ref(),
                bare.as_os_str(),
                version.git_ref.as_ref(),
            ],
            transfer_seconds(stored_bytes(&bare.join("objects"))),
        )?;
        self.text(
            &target,
            &["update-ref", "--no-deref", "HEAD", &version.git_commit_id],
        )?;
        self.text(&target, &["read-tree", &version.git_commit_id])?;
        Ok(())
    }
    fn compare(&self, source: &Path, base: Option<&str>, head: &str) -> Result<Vec<Change>> {
        validate_oid(head)?;
        self.guard_source(source)?;
        let mut out = Vec::new();
        if let Some(base) = base {
            validate_oid(base)?;
            let bytes = self.run(
                source,
                &[
                    "diff".as_ref(),
                    "--no-ext-diff".as_ref(),
                    "--no-textconv".as_ref(),
                    "--no-renames".as_ref(),
                    "--name-status".as_ref(),
                    "-z".as_ref(),
                    base.as_ref(),
                    head.as_ref(),
                    "--".as_ref(),
                ],
            )?;
            let mut fields = bytes.split(|b| *b == 0).filter(|v| !v.is_empty());
            while let Some(status) = fields.next() {
                let name = fields
                    .next()
                    .ok_or_else(|| Error::new("git_parse", "Missing diff filename"))?;
                let kind = match status.first() {
                    Some(b'A') => "added",
                    Some(b'D') => "deleted",
                    _ => "modified",
                };
                out.push(Change {
                    kind: kind.into(),
                    path: decode_relative(name)?,
                    previous_path: None,
                    size: None,
                });
            }
        } else {
            let bytes = self.run(
                source,
                &[
                    "ls-tree".as_ref(),
                    "-r".as_ref(),
                    "--name-only".as_ref(),
                    "-z".as_ref(),
                    head.as_ref(),
                ],
            )?;
            for name in bytes.split(|b| *b == 0).filter(|v| !v.is_empty()) {
                out.push(Change {
                    kind: "added".into(),
                    path: decode_relative(name)?,
                    previous_path: None,
                    size: None,
                });
            }
        }
        if out.len() > 100_000 {
            return Err(Error::new("scan_limit", "Too many changed paths"));
        }
        Ok(out)
    }
    fn diff_text(&self, source: &Path, path: &Path, base: Option<&str>) -> Result<String> {
        self.inspect(source)?;
        weka_security::child(source, path)?;
        let path = path
            .to_str()
            .ok_or_else(|| Error::new("path_encoding", "Filename must be UTF-8"))?;
        let bytes = if let Some(base) = base {
            validate_oid(base)?;
            self.run(
                source,
                &[
                    "diff".as_ref(),
                    "--no-ext-diff".as_ref(),
                    "--no-textconv".as_ref(),
                    base.as_ref(),
                    "--".as_ref(),
                    path.as_ref(),
                ],
            )?
        } else {
            let object = format!("HEAD:{path}");
            self.run(source, &["show".as_ref(), object.as_ref()])?
        };
        if bytes.len() > 128 * 1024 {
            return Err(Error::new("diff_limit", "Preview exceeds 128 KiB"));
        }
        if bytes.contains(&0) {
            return Err(Error::new("binary_diff", "Binary file: no line diff"));
        }
        String::from_utf8(bytes).map_err(|_| Error::new("binary_diff", "File is not UTF-8 text"))
    }
}
fn validate_oid(value: &str) -> Result<()> {
    if matches!(value.len(), 40 | 64) && value.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(Error::new("invalid_data", "Invalid commit identity"))
    }
}
fn decode_relative(bytes: &[u8]) -> Result<PathBuf> {
    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec()))
    };
    #[cfg(not(unix))]
    let path = PathBuf::from(
        std::str::from_utf8(bytes).map_err(|_| Error::new("path_encoding", "Invalid filename"))?,
    );
    weka_security::relative(&path)?;
    Ok(path)
}

#[cfg(all(test, target_os = "linux"))]
mod selection_tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};
    #[test]
    fn selection_is_explicit_and_rejects_unsafe_executable_paths() {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.weka-test-runs")
            .canonicalize()
            .unwrap();
        let root = parent.join(format!("git-selection-{}", weka_core::id()));
        fs::create_dir(&root).unwrap();
        let binary = root.join("explicit-git");
        fs::write(&binary, b"#!/bin/sh\nexit 91\n").unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            Git::new(binary.clone()).err().unwrap().code,
            "unsafe_binary"
        );
        assert_eq!(Git::new(root.clone()).err().unwrap().code, "unsafe_binary");
        assert!(Git::selected_binary(Some(PathBuf::from("relative-git"))).is_err());
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        let selected = Git::selected_binary(Some(binary.clone())).unwrap();
        assert_eq!(
            selected.binary, binary,
            "Explicit selection must not fall back to PATH"
        );
        assert_eq!(
            Git::selected_binary(None).unwrap().binary,
            PathBuf::from("/usr/bin/git")
        );
        let link = root.join("linked-git");
        std::os::unix::fs::symlink(&binary, &link).unwrap();
        assert_eq!(Git::new(link).err().unwrap().code, "symlink");
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o722)).unwrap();
        assert_eq!(Git::new(binary).err().unwrap().code, "unsafe_binary");
    }
}
