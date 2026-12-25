//! Native secret selection. Memory storage is injectable, never a native fallback.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use weka_core::{Error, Result, Secret, SecretStore};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::LinuxSecrets;
#[cfg(all(feature = "native-candidates", target_os = "windows"))]
mod windows;
#[cfg(all(feature = "native-candidates", target_os = "windows"))]
pub use windows::WindowsSecrets;
#[cfg(all(feature = "native-candidates", target_os = "macos"))]
mod macos;
#[cfg(all(feature = "native-candidates", target_os = "macos"))]
pub use macos::MacOsSecrets;

pub fn native_secret_store() -> Result<Arc<dyn SecretStore>> {
    #[cfg(target_os = "linux")]
    {
        Ok(Arc::new(LinuxSecrets::production()))
    }
    #[cfg(all(feature = "native-candidates", target_os = "windows"))]
    {
        Ok(Arc::new(WindowsSecrets::production()))
    }
    #[cfg(all(feature = "native-candidates", target_os = "macos"))]
    {
        Ok(Arc::new(MacOsSecrets::production()))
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
            "Native secret storage is not qualified for this platform; no plaintext fallback",
        ))
    }
}

#[derive(Default)]
pub struct MemorySecrets(Mutex<HashMap<String, Secret>>);
impl SecretStore for MemorySecrets {
    fn put(&self, id: &str, value: &Secret) -> Result<()> {
        weka_core::valid_id(id)?;
        let mut map = self
            .0
            .lock()
            .map_err(|_| Error::new("keyring_unavailable", "Secret store unavailable"))?;
        if let Some(old) = map.get(id)
            && old.expose() != value.expose()
        {
            return Err(Error::new(
                "secret_exists",
                "Existing secret will not be replaced",
            ));
        }
        map.insert(id.into(), value.clone());
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Secret> {
        self.0
            .lock()
            .map_err(|_| Error::new("keyring_unavailable", "Secret store unavailable"))?
            .get(id)
            .cloned()
            .ok_or_else(|| Error::new("secret_missing", "Vault secret unavailable"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn injected_memory_secrets_are_opaque_and_never_replace_a_key() {
        let store = MemorySecrets::default();
        let id = weka_core::id();
        let secret = Secret::new(weka_core::id()).unwrap();
        store.put(&id, &secret).unwrap();
        assert!(store.get(&id).unwrap().expose() == secret.expose());
        assert!(format!("{secret:?}") == "[REDACTED]");
        assert_eq!(
            store
                .put(&id, &Secret::new(weka_core::id()).unwrap())
                .unwrap_err()
                .code,
            "secret_exists"
        );
    }
    #[cfg(any(
        target_os = "linux",
        all(
            feature = "native-candidates",
            any(target_os = "windows", target_os = "macos")
        )
    ))]
    #[test]
    fn native_factory_constructs_without_fetching_any_secret() {
        assert!(native_secret_store().is_ok());
    }
}
