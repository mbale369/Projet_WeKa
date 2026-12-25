//! Secret Service on a private Unix session bus, with explicit refusal of prompts.
//! The standard "plain" transport is local only; storage is delegated to the OS.
//! No crypto is reimplemented. Same-UID/root memory or bus inspection is out of scope.
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::Duration,
};
use weka_core::{Error, Result, Secret, SecretStore};
use zbus::{Dict, OwnedObjectPath, OwnedVariant, Variant};

pub struct LinuxSecrets {
    namespace: &'static str,
    created: Mutex<HashSet<String>>,
}
enum Operation<'a> {
    Put(&'a Secret),
    Get,
    DeleteTest(&'a Secret),
}
fn err() -> Error {
    Error::new(
        "keyring_unavailable",
        "System Secret Service operation failed; no secret or raw reply exposed",
    )
}
impl LinuxSecrets {
    pub fn production() -> Self {
        Self {
            namespace: "WeKa/vault",
            created: Mutex::new(HashSet::new()),
        }
    }
    pub fn dedicated_test() -> Self {
        Self {
            namespace: "WeKa/test/v0.3.0",
            created: Mutex::new(HashSet::new()),
        }
    }
    pub fn remove_owned_test(&self, id: &str, expected: &Secret) -> Result<()> {
        if self.namespace != "WeKa/test/v0.3.0"
            || !self.created.lock().map_err(|_| err())?.contains(id)
        {
            return Err(Error::new(
                "permission_denied",
                "Only an entry created by this dedicated test can be deleted",
            ));
        }
        self.access(id, Operation::DeleteTest(expected))?;
        self.created.lock().map_err(|_| err())?.remove(id);
        Ok(())
    }
    fn access(&self, id: &str, op: Operation<'_>) -> Result<Option<Secret>> {
        weka_core::valid_id(id)?;
        let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").map_err(|_| err())?;
        if !address.starts_with("unix:") || address.contains(';') || address.contains("tcp:") {
            return Err(Error::new(
                "keyring_unavailable",
                "Private Unix session bus required",
            ));
        }
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                let conn = zbus::connection::Builder::session()
                    .method_timeout(Duration::from_secs(2))
                    .build()
                    .await
                    .map_err(|_| err())?;
                let service = zbus::Proxy::new(
                    &conn,
                    "org.freedesktop.secrets",
                    "/org/freedesktop/secrets",
                    "org.freedesktop.Secret.Service",
                )
                .await
                .map_err(|_| err())?;
                let collection_path: OwnedObjectPath = service
                    .call("ReadAlias", &("default",))
                    .await
                    .map_err(|_| err())?;
                if collection_path.as_str() == "/" {
                    return Err(err());
                }
                let collection = zbus::Proxy::new(
                    &conn,
                    "org.freedesktop.secrets",
                    collection_path,
                    "org.freedesktop.Secret.Collection",
                )
                .await
                .map_err(|_| err())?;
                if collection
                    .get_property::<bool>("Locked")
                    .await
                    .map_err(|_| err())?
                {
                    return Err(Error::new(
                        "keyring_locked",
                        "Collection is locked; no unlock or prompt requested",
                    ));
                }
                let (_reply, session): (OwnedVariant, OwnedObjectPath) = service
                    .call("OpenSession", &("plain", Variant::from("")))
                    .await
                    .map_err(|_| err())?;
                let result = async {
                    let attrs = HashMap::from([("application", self.namespace), ("vault", id)]);
                    let items: Vec<OwnedObjectPath> = collection
                        .call("SearchItems", &(attrs.clone(),))
                        .await
                        .map_err(|_| err())?;
                    if items.len() > 1 {
                        return Err(Error::new(
                            "secret_ambiguous",
                            "Duplicate scoped entries refused",
                        ));
                    }
                    let label = format!("{}/{id}", self.namespace);
                    if items.is_empty() {
                        let Operation::Put(value) = op else {
                            return Err(Error::new("secret_missing", "Vault secret unavailable"));
                        };
                        let mut props: HashMap<&str, Variant<'_>> = HashMap::new();
                        props.insert("org.freedesktop.Secret.Item.Label", label.as_str().into());
                        props.insert(
                            "org.freedesktop.Secret.Item.Attributes",
                            Dict::from(attrs).into(),
                        );
                        let secret = (
                            session.clone(),
                            Vec::<u8>::new(),
                            value.expose().as_bytes().to_vec(),
                            "text/plain",
                        );
                        let (item, prompt): (OwnedObjectPath, OwnedObjectPath) = collection
                            .call("CreateItem", &(props, secret, false))
                            .await
                            .map_err(|_| err())?;
                        if prompt.as_str() != "/" || item.as_str() == "/" {
                            return Err(Error::new(
                                "keyring_prompt_required",
                                "Interactive confirmation refused by adapter",
                            ));
                        }
                        self.created.lock().map_err(|_| err())?.insert(id.into());
                        return Ok(None);
                    }
                    let item = zbus::Proxy::new(
                        &conn,
                        "org.freedesktop.secrets",
                        items[0].clone(),
                        "org.freedesktop.Secret.Item",
                    )
                    .await
                    .map_err(|_| err())?;
                    let item_label: String = item.get_property("Label").await.map_err(|_| err())?;
                    if item_label != label {
                        return Err(Error::new("secret_ambiguous", "Scoped item label differs"));
                    }
                    if item
                        .get_property::<bool>("Locked")
                        .await
                        .map_err(|_| err())?
                    {
                        return Err(Error::new(
                            "keyring_locked",
                            "Entry locked; no prompt requested",
                        ));
                    }
                    let stored: (OwnedObjectPath, Vec<u8>, Vec<u8>, String) = item
                        .call("GetSecret", &(session.clone(),))
                        .await
                        .map_err(|_| err())?;
                    let bytes = zeroize::Zeroizing::new(stored.2);
                    let secret =
                        Secret::new(std::str::from_utf8(&bytes).map_err(|_| err())?.to_owned())?;
                    match op {
                        Operation::Get => Ok(Some(secret)),
                        Operation::Put(value) => {
                            if secret.expose() != value.expose() {
                                return Err(Error::new(
                                    "secret_exists",
                                    "Existing secret will not be replaced",
                                ));
                            }
                            Ok(None)
                        }
                        Operation::DeleteTest(expected) => {
                            if secret.expose() != expected.expose() {
                                return Err(Error::new(
                                    "secret_changed",
                                    "Test entry changed; deletion refused",
                                ));
                            }
                            let prompt: OwnedObjectPath =
                                item.call("Delete", &()).await.map_err(|_| err())?;
                            if prompt.as_str() != "/" {
                                return Err(Error::new(
                                    "keyring_prompt_required",
                                    "Deletion prompt refused",
                                ));
                            }
                            Ok(None)
                        }
                    }
                }
                .await;
                if let Ok(proxy) = zbus::Proxy::new(
                    &conn,
                    "org.freedesktop.secrets",
                    session,
                    "org.freedesktop.Secret.Session",
                )
                .await
                {
                    let _: std::result::Result<(), zbus::Error> = proxy.call("Close", &()).await;
                }
                result
            })
            .await
            .map_err(|_| Error::new("keyring_timeout", "Secret Service exceeded five seconds"))?
        })
    }
}
impl SecretStore for LinuxSecrets {
    fn put(&self, id: &str, value: &Secret) -> Result<()> {
        self.access(id, Operation::Put(value))?;
        Ok(())
    }
    fn get(&self, id: &str) -> Result<Secret> {
        self.access(id, Operation::Get)?.ok_or_else(err)
    }
}
