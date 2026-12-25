//! Explicit test executable, never enabled in a production native build.
use std::{
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use weka_core::{Drive, DriveProvider, Result};
use weka_desktop::bridge::{Action, DesktopSession, Provider, Request};
struct FixtureDrive(PathBuf);
impl DriveProvider for FixtureDrive {
    fn drives(&self) -> Result<Vec<Drive>> {
        use std::os::unix::fs::MetadataExt;
        if !self.0.is_dir() {
            return Ok(Vec::new()); // The recipe moves the folder to simulate unplugging.
        }
        Ok(vec![Drive {
            volume_id: "weka-synthetic-volume".into(),
            mount_root: self.0.clone(),
            device_id: self.0.metadata()?.dev(),
            filesystem: "ext4".into(),
            read_only: false,
            external: true,
        }])
    }
    fn available_space(&self, _: &Path) -> Result<u64> {
        Ok(512 * 1024 * 1024)
    }
}
fn main() {
    let root = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("Synthetic fixture root required"),
    )
    .canonicalize()
    .expect("Fixture root exists");
    let allowed = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../.weka-test-runs")
        .canonicalize()
        .expect("Test root exists");
    assert!(
        root.starts_with(&allowed) && root != allowed,
        "Only isolated repository fixtures allowed"
    );
    let mount = root.join("volume");
    if !mount.exists() {
        std::fs::create_dir(&mount).expect("Fixture volume");
    }
    let session = DesktopSession::new(root.join("data"), Provider(Arc::new(FixtureDrive(mount))))
        .expect("Fixture session");
    let memory = Arc::new(weka_security::secrets::MemorySecrets::default());
    let engine = weka_snapshot::Kopia::installed(root.join("snapshot-state"), memory)
        .expect("Verified Kopia fixture adapter");
    let session = session.with_snapshot_engine(Arc::new(engine));
    for line in io::stdin().lock().lines() {
        let response = (|| -> Result<serde_json::Value> {
            let line = line?;
            if line.len() > 65536 {
                return Err(weka_core::Error::new("invalid_data", "Request too large"));
            }
            let request: Request = serde_json::from_str(&line)?;
            let path = match &request {
                Request::AddProject { path, .. } => Some(path),
                Request::Plan {
                    action: Action::Restore { target, .. },
                } => Some(target),
                Request::Plan {
                    action: Action::Initialize { mount, .. },
                } => Some(mount),
                Request::Plan {
                    action: Action::Register { path, .. } | Action::CreateRepo { path, .. },
                } => Some(path),
                _ => None,
            };
            if path.is_some_and(|p| !p.starts_with(&root)) {
                return Err(weka_core::Error::new("unsafe_scope", "Fixture paths only"));
            }
            let mut result = session.call(request)?;
            if result.get("projects").is_some() && result.get("preferences").is_some() {
                result["fixture"] = serde_json::json!(true);
            }
            Ok(result)
        })();
        let output = match response {
            Ok(data) => serde_json::json!({"ok":true,"data":data}),
            Err(error) => serde_json::json!({"ok":false,"error":error}),
        };
        println!("{output}");
        io::stdout().flush().expect("Flush fixture response");
    }
}
