fn main() {
    #[cfg(feature = "native")]
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["desktop_call"])),
    )
    .expect("Tauri application manifest build failed");
}
