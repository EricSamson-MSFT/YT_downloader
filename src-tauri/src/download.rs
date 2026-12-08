//! Running yt-dlp download jobs in the background and streaming progress to the UI.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use ytd_core::progress::{parse_line, OutputLine, Progress};
use ytd_core::DownloadRequest;

use crate::tools;

pub const EVENT: &str = "download-event";

/// Events emitted to the UI on the `download-event` channel.
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DownloadEvent {
    Progress {
        id: u64,
        progress: Progress,
    },
    Done {
        id: u64,
        file: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        frame_rate: Option<f64>,
    },
    Failed {
        id: u64,
        message: String,
    },
    Cancelled {
        id: u64,
    },
}

struct Job {
    pid: u32,
    cancelled: Arc<AtomicBool>,
}

/// Registry of running downloads (managed Tauri state).
#[derive(Default)]
pub struct Downloads {
    next_id: AtomicU64,
    jobs: Mutex<HashMap<u64, Job>>,
}

/// Reads `reader` line by line, tolerating invalid UTF-8.
fn for_each_line(reader: impl Read, mut f: impl FnMut(String)) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => f(String::from_utf8_lossy(&buf).trim_end().to_string()),
        }
    }
}

fn read_stderr(reader: impl Read, mut on_progress: impl FnMut(Progress)) -> Vec<String> {
    let mut lines = Vec::new();
    for_each_line(reader, |line| match parse_line(&line) {
        OutputLine::Progress(progress) => on_progress(progress),
        _ => lines.push(line),
    });
    lines
}

/// Picks the most useful message out of yt-dlp's stderr.
pub fn error_message(stderr: &[String], fallback: &str) -> String {
    let errors: Vec<&str> = stderr
        .iter()
        .filter_map(|l| l.trim().strip_prefix("ERROR:"))
        .map(str::trim)
        .collect();
    if !errors.is_empty() {
        return errors.join("\n");
    }
    stderr
        .iter()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| fallback.to_string())
}

impl Downloads {
    pub fn start(&self, app: AppHandle, request: DownloadRequest) -> Result<u64, String> {
        let ytdlp = tools::find(&app, tools::YTDLP)
            .ok_or("yt-dlp is not installed. Open Settings to install it.")?;
        let ffmpeg = tools::find(&app, tools::FFMPEG);
        let args = request
            .to_args(ffmpeg.as_deref().and_then(Path::parent))
            .map_err(|e| e.to_string())?;

        self.start_with_args(app, ytdlp, args)
    }

    pub fn start_with_args(
        &self,
        app: AppHandle,
        ytdlp: PathBuf,
        args: Vec<String>,
    ) -> Result<u64, String> {
        let mut child: Child = tools::command(&ytdlp)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start yt-dlp: {e}"))?;

        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let cancelled = Arc::new(AtomicBool::new(false));
        self.jobs.lock().unwrap().insert(
            id,
            Job {
                pid: child.id(),
                cancelled: cancelled.clone(),
            },
        );

        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        std::thread::spawn(move || {
            let progress_app = app.clone();
            let stderr_thread = std::thread::spawn(move || {
                // yt-dlp directs screen/progress output to stderr when --print is used.
                read_stderr(stderr, |progress| {
                    let _ = progress_app.emit(EVENT, DownloadEvent::Progress { id, progress });
                })
            });

            let mut file = None;
            let mut frame_rate = None;
            for_each_line(stdout, |line| match parse_line(&line) {
                OutputLine::Progress(progress) => {
                    let _ = app.emit(EVENT, DownloadEvent::Progress { id, progress });
                }
                OutputLine::File(path) => file = Some(path),
                OutputLine::FrameRate(fps) => frame_rate = Some(fps),
                OutputLine::Other(_) => {}
            });

            let status = child.wait();
            let stderr_lines = stderr_thread.join().unwrap_or_default();
            if let Some(state) = tauri::Manager::try_state::<Downloads>(&app) {
                state.jobs.lock().unwrap().remove(&id);
            }

            let event = if cancelled.load(Ordering::SeqCst) {
                DownloadEvent::Cancelled { id }
            } else {
                match status {
                    Ok(s) if s.success() => DownloadEvent::Done {
                        id,
                        file,
                        frame_rate,
                    },
                    Ok(s) => DownloadEvent::Failed {
                        id,
                        message: error_message(&stderr_lines, &format!("yt-dlp exited with {s}")),
                    },
                    Err(e) => DownloadEvent::Failed {
                        id,
                        message: e.to_string(),
                    },
                }
            };
            let _ = app.emit(EVENT, event);
        });

        Ok(id)
    }

    pub fn cancel(&self, id: u64) -> Result<(), String> {
        let jobs = self.jobs.lock().unwrap();
        let job = jobs.get(&id).ok_or("This download is no longer running")?;
        job.cancelled.store(true, Ordering::SeqCst);
        kill_tree(job.pid)
    }
}

/// Terminates yt-dlp together with any ffmpeg child it spawned.
fn kill_tree(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = tools::command(Path::new("taskkill"));
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut cmd = std::process::Command::new("kill");
        cmd.args(["-TERM", &pid.to_string()]);
        cmd
    };
    cmd.stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|_| ())
        .map_err(|e| format!("Could not stop the download: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_message_prefers_error_lines() {
        let lines = vec![
            "WARNING: something minor".to_string(),
            "ERROR: [youtube] abc: Sign in to confirm you're not a bot".to_string(),
        ];
        assert_eq!(
            error_message(&lines, "fallback"),
            "[youtube] abc: Sign in to confirm you're not a bot"
        );
        assert_eq!(
            error_message(&["", "last words", " "].map(String::from), "fb"),
            "last words"
        );
        assert_eq!(error_message(&[], "fallback"), "fallback");
    }

    #[test]
    fn events_serialize_for_the_ui() {
        let json = serde_json::to_value(DownloadEvent::Done {
            id: 3,
            file: Some("a.mp4".into()),
            frame_rate: None,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({"kind": "done", "id": 3, "file": "a.mp4"})
        );
    }

    #[test]
    fn stderr_progress_is_forwarded_without_losing_errors() {
        let mut progress = Vec::new();
        let stderr = b"ytd-progress 50 100 NA 1024 5 avc1 none downloading\r\n\
                       ytd-progress NA NA NA NA NA none none processing\r\n\
                       ERROR: Failed to merge\n";
        let errors = read_stderr(&stderr[..], |p| progress.push(p));
        assert_eq!(progress.len(), 2);
        assert_eq!(progress[0].percent, Some(50.0));
        assert!(progress[1].processing);
        assert_eq!(error_message(&errors, "fallback"), "Failed to merge");
    }

    #[test]
    fn reported_unicode_preview_path_resolves_to_the_created_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("L'\u{e9}t\u{e9} [preview].mp4");
        std::fs::write(&path, b"preview").unwrap();
        let encoded: String = path
            .to_str()
            .unwrap()
            .encode_utf16()
            .map(|unit| format!("\\u{unit:04x}"))
            .collect();
        let stdout = format!("{} \"{encoded}\"\r\n", ytd_core::request::FILE_MARKER);
        assert!(stdout.is_ascii());
        let mut reported = None;
        for_each_line(stdout.as_bytes(), |line| {
            if let OutputLine::File(path) = parse_line(&line) {
                reported = Some(path);
            }
        });
        assert_eq!(
            Path::new(&reported.expect("final file path"))
                .canonicalize()
                .unwrap(),
            path.canonicalize().unwrap()
        );
    }
}
