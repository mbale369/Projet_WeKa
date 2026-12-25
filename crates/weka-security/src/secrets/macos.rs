//! Candidate local login-Keychain adapter; no unlock/create or interactive prompt.
use security_framework::os::macos::keychain::SecKeychain;
use std::{collections::HashSet, sync::Mutex};
use weka_core::{Error, Result, Secret, SecretStore};
static ACCESS: Mutex<()> = Mutex::new(());
const TEST: &str = "WeKa/test/v0.5.0";
pub struct MacOsSecrets {
    namespace: &'static str,
    created: Mutex<HashSet<String>>,
}
fn unavailable() -> Error {
    Error::new(
        "keyring_unavailable",
        "Native Keychain operation unavailable; no unlock or prompt attempted",
    )
}
fn error(e: security_framework::base::Error) -> Error {
    match e.code() {
        -25300 => Error::new("secret_missing", "Native entry unavailable"),
        -25299 => Error::new("secret_exists", "Existing entry is not replaced"),
        _ => unavailable(),
    }
}
impl MacOsSecrets {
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
    fn access<T>(&self, id: &str, work: impl FnOnce(SecKeychain) -> Result<T>) -> Result<T> {
        weka_core::valid_id(id)?;
        let _serial = ACCESS.lock().map_err(|_| unavailable())?;
        // The wrapper's guard re-enables UI on drop. Only obtain it if UI was
        // enabled originally, so an already-disabled process policy stays disabled.
        let _ui = if SecKeychain::user_interaction_allowed().map_err(error)? {
            Some(SecKeychain::disable_user_interaction().map_err(error)?)
        } else {
            None
        };
        work(SecKeychain::default().map_err(error)?)
    }
    fn read(&self, chain: &SecKeychain, id: &str) -> Result<Secret> {
        let (password, _item) = chain
            .find_generic_password(self.namespace, id)
            .map_err(error)?;
        let text = std::str::from_utf8(password.as_ref())
            .map_err(|_| Error::new("invalid_secret", "Native key is not valid UTF-8"))?;
        Secret::new(text.to_owned())
    }
    pub fn remove_owned_test(&self, id: &str, expected: &Secret) -> Result<()> {
        if self.namespace != TEST || !self.created.lock().map_err(|_| unavailable())?.contains(id) {
            return Err(Error::new(
                "permission_denied",
                "Only a test entry created by this instance may be removed",
            ));
        }
        self.access(id, |chain| {
            let (password, item) = chain
                .find_generic_password(self.namespace, id)
                .map_err(error)?;
            if password.as_ref() != expected.expose().as_bytes() {
                return Err(Error::new(
                    "secret_changed",
                    "Test entry changed; removal refused",
                ));
            }
            item.delete();
            match chain.find_generic_password(self.namespace, id) {
                Err(e) if e.code() == -25300 => {}
                _ => {
                    return Err(Error::new(
                        "secret_delete_failed",
                        "Test deletion could not be confirmed",
                    ));
                }
            }
            self.created.lock().map_err(|_| unavailable())?.remove(id);
            Ok(())
        })
    }
}
impl SecretStore for MacOsSecrets {
    fn get(&self, id: &str) -> Result<Secret> {
        self.access(id, |chain| self.read(&chain, id))
    }
    fn put(&self, id: &str, secret: &Secret) -> Result<()> {
        self.access(id, |chain| {
            match self.read(&chain, id) {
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
            // Add, never the framework's set/update helper: a duplicate fails closed.
            chain
                .add_generic_password(self.namespace, id, secret.expose().as_bytes())
                .map_err(error)?;
            if self.namespace == TEST {
                self.created
                    .lock()
                    .map_err(|_| unavailable())?
                    .insert(id.into());
            }
            Ok(())
        })
    }
}
