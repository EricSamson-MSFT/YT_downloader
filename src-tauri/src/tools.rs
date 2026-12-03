//! Discovery, installation and updating of the external tools (yt-dlp, ffmpeg).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use ytd_core::tools::{executable_name, find_tool, ytdlp_download_url};

pub const YTDLP: &str = "yt-dlp";
pub const FFMPEG: &str = "ffmpeg";

/// State of one external tool as shown in the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub path: Option<String>,
    pub version: Option<String>,
    /// Installed (and therefore updatable) by this app.
    pub managed: bool,
    /// Days since the binary was last written (only for managed tools).
    pub age_days: Option<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolProgress<'a> {
    tool: &'a str,
    percent: Option<f64>,
}

/// Creates a `Command` that never flashes a console window on Windows and
/// makes yt-dlp talk UTF-8 regardless of the console code page.
pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Directory where this app installs its own copies of the tools.
pub fn bin_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|dir| dir.join("bin"))
        .map_err(|e| e.to_string())
}

fn search_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(dir) = bin_dir(app) {
        dirs.push(dir);
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        dirs.push(dir);
    }
    dirs
}

/// Finds a tool: app-managed copy first, then next to the executable, then `PATH`.
pub fn find(app: &AppHandle, base: &str) -> Option<PathBuf> {
    find_tool(base, &search_dirs(app), std::env::var_os("PATH").as_deref())
}

fn version_of(base: &str, path: &Path) -> Option<String> {
    let flag = if base == FFMPEG {
        "-version"
    } else {
        "--version"
    };
    let output = command(path).arg(flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let first = text.lines().next()?.trim();
    // "ffmpeg version 7.1-full_build-www.gyan.dev Copyright ..." → "7.1-full_build-www.gyan.dev"
    let version = if base == FFMPEG {
        first.split_whitespace().nth(2).unwrap_or(first)
    } else {
        first
    };
    Some(version.to_string())
}

pub fn status(app: &AppHandle, base: &str) -> ToolStatus {
    let path = find(app, base);
    let managed_dir = bin_dir(app).ok();
    let managed = matches!((&path, &managed_dir), (Some(p), Some(d)) if p.starts_with(d));
    let age_days = path
        .as_ref()
        .filter(|_| managed)
        .and_then(|p| std::fs::metadata(p).ok()?.modified().ok())
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .map(|age| age.as_secs() / 86_400);
    ToolStatus {
        version: path.as_deref().and_then(|p| version_of(base, p)),
        path: path.map(|p| p.to_string_lossy().into_owned()),
        managed,
        age_days,
    }
}

/// Streams `url` into `dest`, reporting progress to the UI as `tool-progress` events.
async fn download(app: &AppHandle, tool: &str, url: &str, dest: &Path) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("YT-Downloader/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Download of {tool} failed: {e}"))?;
    let total = response.content_length();
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut received: u64 = 0;
    let mut last_percent = -1.0;
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        received += chunk.len() as u64;
        let percent = total.map(|t| (received as f64 / t as f64 * 100.0).floor());
        if percent != Some(last_percent) {
            last_percent = percent.unwrap_or(-1.0);
            let _ = app.emit("tool-progress", ToolProgress { tool, percent });
        }
    }
    file.flush().map_err(|e| e.to_string())
}

/// Downloads (or refreshes) the latest standalone yt-dlp into the app bin directory.
/// Keeping yt-dlp current is the single most effective defence against YouTube changes.
pub async fn install_ytdlp(app: &AppHandle) -> Result<ToolStatus, String> {
    let dir = bin_dir(app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(executable_name(YTDLP));
    let partial = dir.join(format!("{}.part", executable_name(YTDLP)));
    download(app, YTDLP, ytdlp_download_url(), &partial).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    std::fs::rename(&partial, &target).map_err(|e| e.to_string())?;
    Ok(status(app, YTDLP))
}

/// Downloads a static ffmpeg build (Windows only).
#[cfg(windows)]
pub async fn install_ffmpeg(app: &AppHandle) -> Result<ToolStatus, String> {
    let url = ytd_core::tools::ffmpeg_download_url().ok_or("No ffmpeg build for this platform")?;
    let dir = bin_dir(app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let archive_path = dir.join("ffmpeg.zip.part");
    download(app, FFMPEG, url, &archive_path).await?;

    let extract = {
        let archive_path = archive_path.clone();
        let dir = dir.clone();
        move || -> Result<(), String> {
            let file = std::fs::File::open(&archive_path).map_err(|e| e.to_string())?;
            let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            let mut extracted = 0;
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
                let entry_name = entry.name().map_err(|e| e.to_string())?;
                // Only fixed, known file names are ever written: no path traversal possible.
                let Some(name) = ytd_core::tools::is_wanted_ffmpeg_entry(&entry_name) else {
                    continue;
                };
                let mut out = std::fs::File::create(dir.join(name)).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                extracted += 1;
            }
            if extracted == 0 {
                return Err("ffmpeg.exe not found in the downloaded archive".into());
            }
            Ok(())
        }
    };
    let result = tauri::async_runtime::spawn_blocking(extract)
        .await
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&archive_path);
    result?;
    Ok(status(app, FFMPEG))
}

#[cfg(not(windows))]
pub async fn install_ffmpeg(_app: &AppHandle) -> Result<ToolStatus, String> {
    Err("Automatic ffmpeg installation is only available on Windows. Please install ffmpeg with your package manager.".into())
}
