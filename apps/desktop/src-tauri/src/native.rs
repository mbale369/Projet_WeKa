use crate::bridge::{DesktopSession, Request};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::Manager;
use weka_core::{Error, Result};
struct NativeState {
    session: Arc<DesktopSession>,
    in_flight: Arc<AtomicBool>,
}
struct Flight(Arc<AtomicBool>);
impl Drop for Flight {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[tauri::command]
async fn desktop_call(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: tauri::State<'_, NativeState>,
    request: Request,
) -> Result<serde_json::Value> {
    if window.label() != "main" {
        return Err(Error::new("permission_denied", "Unapproved window"));
    }
    if matches!(&request, Request::Cancel) {
        return state.session.call(request);
    }
    // Watching disks or choosing a folder must not block, or be blocked by, a task.
    if matches!(&request, Request::Disks | Request::PickFolder { .. }) {
        let session = state.session.clone();
        return tauri::async_runtime::spawn_blocking(move || match request {
            #[cfg(target_os = "linux")]
            Request::PickFolder { title } => {
                let title = title.chars().take(120).collect::<String>();
                let path = weka_storage::folder_picker::pick_folder(&title)?;
                Ok(serde_json::json!({"path":path}))
            }
            request => session.call(request),
        })
        .await
        .map_err(|_| Error::new("internal", "Desktop worker interrupted"))?;
    }
    if state
        .in_flight
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(Error::new("busy", "Another native request is active"));
    }
    let _flight = Flight(state.in_flight.clone());
    let smoke =
        matches!(&request, Request::Snapshot) && std::env::args().any(|a| a == "--smoke-check");
    let session = state.session.clone();
    let result = tauri::async_runtime::spawn_blocking(move || session.call(request))
        .await
        .map_err(|_| Error::new("internal", "Desktop worker interrupted"))?;
    if smoke && let Ok(snapshot) = &result {
        println!(
            "{}",
            serde_json::json!({"native_ipc":"PASS","projects":snapshot["projects"].as_array().map(Vec::len),"window":"main"})
        );
        std::thread::spawn(move || {
            // Waits for the loaded page, then reports what the real window applied.
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(300));
                let exit = app.clone();
                let _ = window.eval_with_callback(
                    "document.querySelector('.disk-pill')?({language:document.documentElement.lang,mode:document.documentElement.dataset.theme,computer_dark:matchMedia('(prefers-color-scheme: dark)').matches}):null",
                    move |seen| {
                        if seen.contains("language") {
                            println!("{seen}");
                            exit.exit(0);
                        }
                    },
                );
            }
            eprintln!("The page did not finish loading");
            app.exit(1);
        });
    }
    result
}
pub fn run() {
    let mut args = std::env::args().skip(1);
    let mut explicit = None;
    let mut smoke_requested = false;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--data-dir" => {
                let value = args
                    .next()
                    .filter(|v| !v.starts_with("--"))
                    .unwrap_or_else(|| {
                        eprintln!("--data-dir requires an absolute directory");
                        std::process::exit(2)
                    });
                explicit = Some(PathBuf::from(value));
            }
            "--smoke-check" => smoke_requested = true,
            "--help" | "-h" => {
                println!(
                    "WeKa Desktop {}\nUsage: weka-desktop [--data-dir ABSOLUTE_DIRECTORY]\nDiagnostic: --smoke-check requires an isolated explicit --data-dir",
                    env!("CARGO_PKG_VERSION")
                );
                return;
            }
            _ => {
                eprintln!("Unsupported option. Use --help.");
                std::process::exit(2)
            }
        }
    }
    if smoke_requested && explicit.is_none() {
        eprintln!("--smoke-check requires an explicit synthetic --data-dir");
        std::process::exit(2);
    }
    let data_dir = explicit
        .map(Ok)
        .unwrap_or_else(weka_security::default_data_dir)
        .expect("Explicit or native user data directory required");
    let session = Arc::new(
        DesktopSession::native(data_dir).expect("Cannot open approved local data directory"),
    );
    let webview_data = session.data_dir.join("webview");
    tauri::Builder::default()
        .manage(NativeState {
            session,
            in_flight: Arc::new(AtomicBool::new(false)),
        })
        .setup(move |app| {
            weka_security::create_private_directories(&webview_data)?;
            let config = app
                .config()
                .app
                .windows
                .first()
                .ok_or("Main window configuration missing")?;
            tauri::WebviewWindowBuilder::from_config(app, config)?
                .data_directory(webview_data.clone())
                .build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<NativeState>();
                if state.in_flight.load(Ordering::SeqCst) || state.session.is_busy() {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![desktop_call])
        .run(tauri::generate_context!())
        .expect("WeKa native runtime failed");
}
