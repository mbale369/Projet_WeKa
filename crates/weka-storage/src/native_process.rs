//! Fixed local metadata tools only; no user data is composed into shell code.
use std::{
    ffi::{OsStr, OsString},
    path::Path,
    process::Stdio,
    time::Duration,
};
use tokio::io::AsyncReadExt;
use weka_core::{Error, Result};
pub(crate) fn run(
    program: &Path,
    args: &[&OsStr],
    environment: &[(OsString, OsString)],
    timeout: Duration,
) -> Result<Vec<u8>> {
    let program = weka_security::no_symlinks(program)?;
    if !program.metadata()?.is_file() {
        return Err(Error::new(
            "unsafe_binary",
            "Native metadata tool must be a regular file",
        ));
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let mut command = tokio::process::Command::new(program);
            command
                .env_clear()
                .envs(environment.iter().cloned())
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            let mut child = command.spawn()?;
            let mut stdout = child
                .stdout
                .take()
                .ok_or_else(|| Error::new("native_io", "Native stdout unavailable"))?
                .take(1024 * 1024 + 1);
            let mut stderr = child
                .stderr
                .take()
                .ok_or_else(|| Error::new("native_io", "Native stderr unavailable"))?
                .take(32 * 1024);
            let read = async {
                let mut out = Vec::new();
                stdout.read_to_end(&mut out).await?;
                Ok::<_, std::io::Error>(out)
            };
            let errors = async {
                let mut err = Vec::new();
                stderr.read_to_end(&mut err).await?;
                Ok::<_, std::io::Error>(err)
            };
            let (status, out, _) = tokio::time::timeout(timeout, async {
                tokio::try_join!(child.wait(), read, errors)
            })
            .await
            .map_err(|_| {
                Error::new(
                    "native_timeout",
                    "Native metadata tool exceeded its deadline",
                )
            })??;
            if !status.success() {
                return Err(Error::new(
                    "native_tool_failed",
                    "Native metadata tool failed; raw diagnostics are not exported",
                ));
            }
            if out.len() > 1024 * 1024 {
                return Err(Error::new(
                    "native_limit",
                    "Native metadata response exceeds one MiB",
                ));
            }
            Ok(out)
        })
}
