use std::path::Path;
use std::sync::Mutex;

use tauri::{AppHandle, Manager, State};
use tempfile::TempDir;

use crate::{download::Downloads, tools};

#[derive(Default)]
pub struct Previews(Mutex<Vec<(u64, TempDir)>>);

impl Previews {
    pub fn cleanup(&self, downloads: &Downloads) {
        for (id, dir) in self.0.lock().unwrap().drain(..) {
            if let Err(err) = downloads.cancel(id) {
                if err != "This download is no longer running" {
                    eprintln!("Could not stop preview during cleanup: {err}");
                }
            }
            if let Err(err) = dir.close() {
                eprintln!("Could not remove temporary preview: {err}");
            }
        }
    }

    fn file(&self, path: &str) -> Result<String, String> {
        let path = Path::new(path)
            .canonicalize()
            .map_err(|e| format!("Could not read the preview file {path:?}: {e}"))?;
        let owned = self.0.lock().unwrap().iter().any(|(_, dir)| {
            dir.path()
                .canonicalize()
                .is_ok_and(|root| path.starts_with(root))
        });
        if !owned || !path.is_file() || path.extension().is_none_or(|ext| ext != "mp4") {
            return Err("The preview file is not an app-created MP4.".into());
        }
        Ok(path.to_string_lossy().into_owned())
    }
}

#[tauri::command]
pub fn start_preview(
    app: AppHandle,
    downloads: State<'_, Downloads>,
    previews: State<'_, Previews>,
    url: String,
    cookies_from_browser: Option<String>,
) -> Result<u64, String> {
    let ytdlp = tools::find(&app, tools::YTDLP)
        .ok_or("yt-dlp is not installed. Open Settings to install it.")?;
    let ffmpeg = tools::find(&app, tools::FFMPEG)
        .ok_or("ffmpeg is required for local previews. Open Settings to install it.")?;
    let ffmpeg_dir = ffmpeg
        .parent()
        .ok_or("Could not locate the ffmpeg folder")?;
    let root = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("previews");
    std::fs::create_dir_all(&root)
        .map_err(|e| format!("Could not create the preview cache: {e}"))?;
    let dir = tempfile::Builder::new()
        .prefix("preview-")
        .tempdir_in(root)
        .map_err(|e| format!("Could not create a temporary preview folder: {e}"))?;
    let args = ytd_core::preview::preview_args(url, cookies_from_browser, dir.path(), ffmpeg_dir)
        .map_err(|e| e.to_string())?;
    let id = downloads.start_with_args(app, ytdlp, args)?;
    previews.0.lock().unwrap().push((id, dir));
    Ok(id)
}

#[tauri::command]
pub fn preview_file(previews: State<'_, Previews>, path: String) -> Result<String, String> {
    previews.file(&path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_serves_owned_mp4_files_and_removes_cache_on_exit() {
        let previews = Previews::default();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let mp4 = root.join("preview.mp4");
        let other = root.join("other.txt");
        std::fs::write(&mp4, b"test video").unwrap();
        std::fs::write(&other, b"not video").unwrap();
        assert!(previews.file(mp4.to_str().unwrap()).is_err());
        previews.0.lock().unwrap().push((123, dir));
        assert!(previews.file(mp4.to_str().unwrap()).is_ok());
        assert!(previews.file(other.to_str().unwrap()).is_err());
        previews.cleanup(&Downloads::default());
        assert!(!root.exists());
    }
}
