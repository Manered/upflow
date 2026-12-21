use crate::Application;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, State};
use tokio_util::sync::CancellationToken;
use upflow_engine::{Conversion, Error, Event, Media, Output, Settings, Tools};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    job_id: String,
    #[serde(flatten)]
    event: Event,
}

#[tauri::command]
pub(crate) fn get_settings(state: State<'_, Application>) -> Settings {
    state.snapshot()
}

#[tauri::command]
pub(crate) fn save_settings(
    value: Settings,
    state: State<'_, Application>,
) -> Result<Settings, Error> {
    let mut settings = state.settings.lock().expect("settings lock");
    value.save(&state.data_directory.join("settings.json"))?;
    *settings = value;
    Ok(settings.clone())
}

#[tauri::command]
pub(crate) async fn inspect_media(
    path: PathBuf,
    state: State<'_, Application>,
) -> Result<Media, Error> {
    let tools = Tools::locate(&state.snapshot())?;
    let cancel = CancellationToken::new();
    {
        let mut activity = state.activity.lock().expect("activity lock");
        if activity.closing || activity.conversion.is_some() {
            return Err(Error::new("busy", "A conversion is already running.", ""));
        }
        if let Some(previous_inspection) = activity.inspection.replace(cancel.clone()) {
            previous_inspection.cancel();
        }
    }
    upflow_engine::inspect(&path, &tools, &cancel).await
}

#[tauri::command]
pub(crate) async fn start_conversion(
    job_id: String,
    queue_id: String,
    path: PathBuf,
    bitrate_kbps: u32,
    app: AppHandle,
    state: State<'_, Application>,
) -> Result<Output, Error> {
    let mut settings = state.snapshot();
    settings.video_bitrate_kbps = bitrate_kbps;
    let tools = Tools::locate(&settings)?;
    let cancel = CancellationToken::new();
    let mut checkpoint = {
        let mut activity = state.activity.lock().expect("activity lock");
        if activity.closing || activity.conversion.is_some() {
            return Err(Error::new("busy", "A conversion is already running.", ""));
        }
        if let Some(inspection) = activity.inspection.take() {
            inspection.cancel();
        }
        if activity.pending_cancellation.take().as_ref() == Some(&job_id) {
            cancel.cancel();
        }
        activity.conversion = Some((job_id.clone(), cancel.clone()));
        activity.checkpoints.remove(&queue_id)
    };
    let conversion = Conversion {
        source: path,
        directory: None,
        settings,
        log_directory: state.data_directory.join("logs"),
        tools,
    };
    let result = upflow_engine::convert_with_retry(
        conversion,
        cancel,
        |event| {
            let update = Update {
                job_id: job_id.clone(),
                event,
            };
            let _ = app.emit_to("main", "conversion-update", update);
        },
        &mut checkpoint,
    )
    .await;
    let closing = {
        let mut activity = state.activity.lock().expect("activity lock");
        activity.conversion = None;
        if !activity.closing {
            if let Some(checkpoint) = checkpoint.take() {
                activity.checkpoints.insert(queue_id, checkpoint);
            }
        }
        activity.closing
    };
    drop(checkpoint);
    if closing {
        app.exit(0);
    }
    result
}

#[tauri::command]
pub(crate) fn discard_checkpoints(queue_ids: Vec<String>, state: State<'_, Application>) {
    let mut activity = state.activity.lock().expect("activity lock");
    for id in queue_ids {
        activity.checkpoints.remove(&id);
    }
}

#[tauri::command]
pub(crate) fn cancel_conversion(job_id: String, state: State<'_, Application>) {
    let mut activity = state.activity.lock().expect("activity lock");
    if let Some((running_job_id, cancel)) = &activity.conversion {
        if *running_job_id == job_id {
            cancel.cancel();
        }
    } else {
        // an immediate cancel click can land before the async start command even runs
        activity.pending_cancellation = Some(job_id);
    }
}

#[tauri::command]
pub(crate) fn open_url(url: String) -> Result<(), Error> {
    const ALLOWED: [&str; 3] = [
        "https://upflow.manere.dev/",
        "https://github.com/Manered/upflow",
        "https://github.com/Manered/upflow/releases/latest",
    ];
    if !ALLOWED.contains(&url.as_str()) {
        return Err(Error::new("openUrl", "This link is not allowed.", url));
    }
    tauri_plugin_opener::open_url(&url, None::<&str>)
        .map_err(|error| Error::new("openUrl", "Could not open the link.", error))
}

/// true when the release tag is a newer version than the running app
fn is_newer_version(tag: &str, current: &str) -> bool {
    let numbers = |version: &str| -> Vec<u64> {
        version
            .trim()
            .strip_prefix(['v', 'V'])
            .unwrap_or(version.trim())
            .split('.')
            .map(|part| {
                part.split('-')
                    .next()
                    .unwrap_or(part)
                    .parse::<u64>()
                    .unwrap_or(0)
            })
            .collect()
    };
    let (tag_numbers, current_numbers) = (numbers(tag), numbers(current));
    for index in 0..tag_numbers.len().max(current_numbers.len()) {
        let tag_part = tag_numbers.get(index).copied().unwrap_or(0);
        let current_part = current_numbers.get(index).copied().unwrap_or(0);
        if tag_part != current_part {
            return tag_part > current_part;
        }
    }
    false
}

#[derive(Serialize)]
pub(crate) struct LatestRelease {
    version: String,
}

/// check github for a newer release, anything that goes wrong (offline, rate
/// limits, no releases, unreleased builds) just stays silent
#[tauri::command]
pub(crate) async fn latest_release(app: AppHandle) -> Result<Option<LatestRelease>, Error> {
    let current = app.package_info().version.to_string();
    let found = tauri::async_runtime::spawn_blocking(move || {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(5)))
            .build()
            .new_agent();
        let mut response = agent
            .get("https://api.github.com/repos/Manered/upflow/releases/latest")
            .header("User-Agent", "upflow")
            .call()
            .ok()?;
        let release: serde_json::Value = response.body_mut().read_json().ok()?;
        let tag = release.get("tag_name")?.as_str()?.trim();
        if !is_newer_version(tag, &current) {
            return None;
        }
        Some(LatestRelease {
            version: tag.strip_prefix(['v', 'V']).unwrap_or(tag).to_owned(),
        })
    })
    .await
    .map_err(|error| Error::new("update", "Could not check for updates.", error))?;
    Ok(found)
}

#[tauri::command]
pub(crate) async fn open_result(path: PathBuf, reveal: bool) -> Result<(), Error> {
    if !path.is_absolute() || !path.is_file() {
        return Err(Error::new(
            "missingOutput",
            "The exported video could not be found.",
            path.display(),
        ));
    }
    let result = if reveal {
        tauri_plugin_opener::reveal_item_in_dir(&path)
    } else {
        tauri_plugin_opener::open_path(&path, None::<&str>)
    };
    result.map_err(|error| Error::new("openOutput", "Could not open the exported video.", error))
}

#[tauri::command]
pub(crate) fn tools_missing(state: State<'_, Application>) -> bool {
    // debug builds run from the dev tree with no tools beside the exe, so only
    // packaged builds get the extraction screen
    if cfg!(debug_assertions) {
        return false;
    }
    let settings = state.snapshot();
    settings.ffmpeg_path.is_none() && Tools::locate(&settings).is_err()
}

#[tauri::command]
pub(crate) fn confirm_close(app: AppHandle, state: State<'_, Application>) {
    let running = {
        let mut activity = state.activity.lock().expect("activity lock");
        activity.closing = true;
        activity.checkpoints.clear();
        if let Some(inspection) = &activity.inspection {
            inspection.cancel();
        }
        if let Some((_, cancel)) = &activity.conversion {
            cancel.cancel();
        }
        activity.conversion.is_some()
    };
    if !running {
        app.exit(0);
    }
}
