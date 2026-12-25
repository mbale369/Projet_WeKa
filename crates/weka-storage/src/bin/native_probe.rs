//! Candidate-native read probe only. No key read/write, mount or backup operation.
use weka_core::DriveProvider;
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help") {
        println!(
            "weka-native-probe [--read-volumes]\nRead-only candidate probe; never reads/writes keychain entries or a vault."
        );
        return;
    }
    if args.iter().any(|a| a != "--read-volumes") || args.len() > 1 {
        eprintln!("Unsupported probe option");
        std::process::exit(2);
    }
    let mut value = serde_json::json!({"status":"CANDIDATE_NOT_NATIVE_QUALIFIED","platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,"version":env!("CARGO_PKG_VERSION"),"native_vault_writes":cfg!(target_os="linux"),"keychain_access_performed":false});
    if args.iter().any(|a| a == "--read-volumes") {
        match weka_storage::native_drives().and_then(|p| p.drives()) {
            Ok(drives) => {
                value["volume_count"] = drives.len().into();
                value["external_count"] = drives.iter().filter(|d| d.external).count().into();
                value["read_only_count"] = drives.iter().filter(|d| d.read_only).count().into();
            }
            Err(error) => {
                println!(
                    "{}",
                    serde_json::json!({"status":"BLOCKED","code":error.code,"private_volume_data_exported":false})
                );
                std::process::exit(3);
            }
        }
    }
    println!("{value}");
}
