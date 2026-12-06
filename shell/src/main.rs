#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use std::{collections::HashMap, path::PathBuf, sync::Mutex};

use tauri::{Emitter, Manager, WindowEvent};
use upflow_engine::{PassCheckpoint, Settings};
use tokio_util::sync::CancellationToken;

pub(crate) struct Application {
    pub(crate) data_directory: PathBuf,
    pub(crate) settings: Mutex<Settings>,
    pub(crate) activity: Mutex<Activity>,
}

#[derive(Default)]
pub(crate) struct Activity {
    pub(crate) conversion: Option<(String, CancellationToken)>,
    pub(crate) pending_cancellation: Option<String>,
    pub(crate) inspection: Option<CancellationToken>,
    pub(crate) checkpoints: HashMap<String, PassCheckpoint>,
    pub(crate) closing: bool,
}

impl Application {
    pub(crate) fn snapshot(&self) -> Settings {
        self.settings.lock().expect("settings lock").clone()
    }
}

/// windows drops toasts from apps without a registered identity, which is any
/// app that just runs from a folder, so register one on every launch
#[cfg(windows)]
fn register_notification_identity() {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok((key, _)) = hkcu.create_subkey("Software\\Classes\\AppUserModelId\\dev.manere.upflow")
    else {
        return;
    };
    let _ = key.set_value("DisplayName", &"upflow");
    // toast icons want an image file, so the icon ships next to the exe
    let icon = exe
        .parent()
        .expect("executable has a parent")
        .join("icon.ico");
    if icon.is_file() {
        let _ = key.set_value("IconUri", &icon.to_string_lossy().into_owned());
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data_directory = app.path().app_local_data_dir()?;
            let current = data_directory.join("settings.json");
            let settings_path = if matches!(current.try_exists(), Ok(false)) {
                data_directory
                    .with_file_name("gg.manere.upflow")
                    .join("settings.json")
            } else {
                current
            };
            app.manage(Application {
                settings: Mutex::new(Settings::load(&settings_path)),
                activity: Mutex::new(Activity::default()),
                data_directory,
            });
            #[cfg(windows)]
            register_notification_identity();
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.emit("close-requested", ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::inspect_media,
            commands::start_conversion,
            commands::cancel_conversion,
            commands::discard_checkpoints,
            commands::open_url,
            commands::open_result,
            commands::confirm_close,
            commands::tools_missing,
            commands::latest_release,
        ])
        .run(tauri::generate_context!())
        .expect("could not start upflow");
}
