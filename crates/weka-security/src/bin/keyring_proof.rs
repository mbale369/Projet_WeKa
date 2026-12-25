//! Only the newly created dedicated test entry is ever accessed/deleted.
#[cfg(target_os = "linux")]
use weka_core::{Secret, SecretStore};
#[cfg(target_os = "linux")]
use weka_security::secrets::LinuxSecrets;
#[cfg(target_os = "linux")]
fn main() {
    let store = LinuxSecrets::dedicated_test();
    let id = weka_core::id();
    let secret = Secret::new(format!("{}-{}", weka_core::id(), weka_core::id()))
        .expect("Synthetic random secret");
    let result = (|| -> weka_core::Result<()> {
        store.put(&id, &secret)?;
        let read = store.get(&id)?;
        if read.expose() != secret.expose() {
            return Err(weka_core::Error::new(
                "secret_changed",
                "Dedicated test value differed",
            ));
        }
        store.remove_owned_test(&id, &secret)?;
        if store.get(&id).is_ok() {
            return Err(weka_core::Error::new(
                "secret_delete_failed",
                "Dedicated test entry remains",
            ));
        }
        Ok(())
    })();
    match result {
        Ok(()) => println!(
            "{{\"status\":\"PASS\",\"namespace\":\"WeKa/test/v0.3.0\",\"created_read_deleted\":true,\"secret_exposed\":false}}"
        ),
        Err(error) => {
            let cleanup = store.remove_owned_test(&id, &secret).is_ok();
            println!(
                "{{\"status\":\"BLOCKED\",\"code\":\"{}\",\"test_entry_cleanup_ack\":{},\"secret_exposed\":false}}",
                error.code, cleanup
            );
            std::process::exit(3);
        }
    }
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Unsupported native keyring proof platform; no test executed");
    std::process::exit(2);
}
