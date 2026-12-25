//! Metadata-only reconciliation of paths selected by Git (respects .gitignore).
pub mod tree;
use std::path::Path;
use weka_core::{Result, Scan, Scanner};
pub struct MetadataScanner;
impl Scanner for MetadataScanner {
    fn scan(&self, root: &Path, mut status: Scan) -> Result<Scan> {
        for change in &mut status.changes {
            let path = weka_security::child(root, &change.path)?;
            if change.kind != "deleted" {
                change.size = Some(path.metadata()?.len());
            }
        }
        Ok(status)
    }
}
