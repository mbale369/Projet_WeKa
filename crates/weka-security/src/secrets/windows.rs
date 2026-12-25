//! Candidate Credential Manager adapter. Local persistence, exact entries, no enumeration.
use keyring_core::{Entry, api::CredentialStoreApi};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};
use weka_core::{Error, Result, Secret, SecretStore};
static ACCESS: Mutex<()> = Mutex::new(());
const TEST: &str = "WeKa/test/v0.5.0";
pub struct WindowsSecrets {
    namespace: &'static str,
    created: Mutex<HashSet<String>>,
}
fn error(e: keyring_core::Error) -> Error {
    match e {
        keyring_core::Error::NoEntry => Error::new("secret_missing", "Native entry unavailable"),
        _ => Error::new(
            "keyring_unavailable",
            "Credential Manager operation failed; raw details withheld",
        ),
    }
}
fn unavailable() -> Error {
    Error::new("keyring_unavailable", "Native secret operation unavailable")
}
impl WindowsSecrets {
    pub fn production() -> Self {
        Self {
            namespace: "WeKa/vault",
            created: Mutex::new(HashSet::new()),
        }
    }
    pub fn dedicated_test() -> Self {
        Self {
            namespace: TEST,
            created: Mutex::new(HashSet::new()),
        }
    }
    fn entry(&self, id: &str) -> Result<Entry> {
        weka_core::valid_id(id)?;
        let store = windows_native_keyring_store::Store::new().map_err(error)?;
        store
            .build(
                self.namespace,
                id,
                Some(&HashMap::from([("persistence", "Local")])),
            )
            .map_err(error)
    }
    fn read(entry: &Entry) -> Result<Secret> {
        let attrs = entry.get_attributes().map_err(error)?;
        if !attrs
            .get("persistence")
            .is_some_and(|v| v.eq_ignore_ascii_case("Local"))
        {
            return Err(Error::new(
                "keyring_policy",
                "Non-local credential persistence refused",
            ));
        }
        Secret::new(entry.get_password().map_err(error)?)
    }
    pub fn remove_owned_test(&self, id: &str, expected: &Secret) -> Result<()> {
        if self.namespace != TEST || !self.created.lock().map_err(|_| unavailable())?.contains(id) {
            return Err(Error::new(
                "permission_denied",
                "Only a test entry created by this instance may be removed",
            ));
        }
        let _lock = ACCESS.lock().map_err(|_| unavailable())?;
        let entry = self.entry(id)?;
        if Self::read(&entry)?.expose() != expected.expose() {
            return Err(Error::new(
                "secret_changed",
                "Test entry changed; removal refused",
            ));
        }
        entry.delete_credential().map_err(error)?;
        self.created.lock().map_err(|_| unavailable())?.remove(id);
        Ok(())
    }
}
impl SecretStore for WindowsSecrets {
    fn get(&self, id: &str) -> Result<Secret> {
        let _lock = ACCESS.lock().map_err(|_| unavailable())?;
        Self::read(&self.entry(id)?)
    }
    fn put(&self, id: &str, secret: &Secret) -> Result<()> {
        let _lock = ACCESS.lock().map_err(|_| unavailable())?;
        let entry = self.entry(id)?;
        match Self::read(&entry) {
            Ok(old) => {
                return if old.expose() == secret.expose() {
                    Ok(())
                } else {
                    Err(Error::new(
                        "secret_exists",
                        "A different key already exists; replacement refused",
                    ))
                };
            }
            Err(e) if e.code == "secret_missing" => {}
            Err(e) => return Err(e),
        }
        // Callers performing repository setup hold the vault lock across this operation.
        // The OS API has no create-only CAS against an unrelated same-user writer.
        entry.set_password(secret.expose()).map_err(error)?;
        if self.namespace == TEST {
            self.created
                .lock()
                .map_err(|_| unavailable())?
                .insert(id.into());
        }
        Ok(())
    }
}
