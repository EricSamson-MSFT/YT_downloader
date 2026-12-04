// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod download;
mod preview;
mod tools;

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use ytd_core::request::{validate_url, SUPPORTED_BROWSERS};
use ytd_core::{DownloadRequest, VideoInfo};

use download::Downloads;
use tools::ToolStatus;

const RELEASE_PAGE: &str = "https://github.com/EricSamson-MSFT/YT_downloader/releases/latest";

#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
async fn check_app_update(app: AppHandle) -> Result<ytd_core::release::ReleaseStatus, String> {
    let response = reqwest::Client::builder()
        .user_agent(concat!("YT-Downloader/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("Could not create update client: {e}"))?
        .get("https://api.github.com/repos/EricSamson-MSFT/YT_downloader/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Could not check GitHub for updates: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Could not read the release response: {e}"))?;
    ytd_core::release::ReleaseStatus::from_json(&response, &app.package_info().version.to_string())
}

#[tauri::command]
fn open_release_page(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(RELEASE_PAGE, None::<&str>)
        .map_err(|e| format!("Could not open the release page: {e}"))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Environment {
    ytdlp: ToolStatus,
    ffmpeg: ToolStatus,
    download_dir: Option<String>,
    can_install_ffmpeg: bool,
    browsers: Vec<&'static str>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_environment(app: AppHandle) -> Result<Environment, String> {
    blocking(move || Environment {
        ytdlp: tools::status(&app, tools::YTDLP),
        ffmpeg: tools::status(&app, tools::FFMPEG),
        download_dir: app
            .path()
            .download_dir()
            .ok()
            .map(|p| p.to_string_lossy().into_owned()),
        can_install_ffmpeg: ytd_core::tools::ffmpeg_download_url().is_some(),
        browsers: SUPPORTED_BROWSERS.to_vec(),
    })
    .await
}

#[tauri::command]
async fn install_ytdlp(app: AppHandle) -> Result<ToolStatus, String> {
    tools::install_ytdlp(&app).await
}

#[tauri::command]
async fn install_ffmpeg(app: AppHandle) -> Result<ToolStatus, String> {
    tools::install_ffmpeg(&app).await
}

#[tauri::command]
async fn fetch_info(
    app: AppHandle,
    url: String,
    cookies_from_browser: Option<String>,
) -> Result<VideoInfo, String> {
    validate_url(&url).map_err(|e| e.to_string())?;
    if let Some(b) = &cookies_from_browser {
        if !SUPPORTED_BROWSERS.contains(&b.as_str()) {
            return Err(format!("Unsupported browser {b:?}"));
        }
    }
    let ytdlp = tools::find(&app, tools::YTDLP)
        .ok_or("yt-dlp is not installed. Open Settings to install it.")?;

    let output = blocking(move || {
        let mut cmd = tools::command(&ytdlp);
        cmd.args(["--dump-single-json", "--no-playlist", "--no-warnings"]);
        if let Some(b) = &cookies_from_browser {
            cmd.args(["--cookies-from-browser", b]);
        }
        cmd.args(["--", url.trim()]).output()
    })
    .await?
    .map_err(|e| format!("Could not start yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let lines: Vec<String> = stderr.lines().map(str::to_owned).collect();
        return Err(download::error_message(&lines, "Could not read this video"));
    }
    VideoInfo::from_json(&String::from_utf8_lossy(&output.stdout)).map_err(|e| e.to_string())
}

#[tauri::command]
fn start_download(
    app: AppHandle,
    downloads: State<'_, Downloads>,
    request: DownloadRequest,
) -> Result<u64, String> {
    downloads.start(app, request)
}

#[tauri::command]
fn cancel_download(downloads: State<'_, Downloads>, id: u64) -> Result<(), String> {
    downloads.cancel(id)
}

#[tauri::command]
async fn pick_folder(app: AppHandle, current: Option<String>) -> Result<Option<String>, String> {
    blocking(move || {
        let mut dialog = app.dialog().file().set_title("Choose download folder");
        if let Some(dir) = current.map(PathBuf::from).filter(|d| d.is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        dialog
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
}

#[tauri::command]
fn reveal_file(app: AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_folder(app: AppHandle, path: String) -> Result<(), String> {
    // Only directories may be opened, so the UI can never be used to launch a file.
    if !PathBuf::from(&path).is_dir() {
        return Err("Folder does not exist".into());
    }
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Downloads::default())
        .manage(preview::Previews::default())
        .invoke_handler(tauri::generate_handler![
            get_app_version,
            check_app_update,
            open_release_page,
            get_environment,
            install_ytdlp,
            install_ffmpeg,
            fetch_info,
            preview::start_preview,
            preview::preview_file,
            start_download,
            cancel_download,
            pick_folder,
            reveal_file,
            open_folder,
        ])
        .build(tauri::generate_context!())
        .expect("error while building YT Downloader")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                app.state::<preview::Previews>()
                    .cleanup(&app.state::<Downloads>());
            }
        });
}
