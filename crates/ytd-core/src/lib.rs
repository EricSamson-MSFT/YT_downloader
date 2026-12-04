//! Core, platform-independent logic for YT Downloader.
//!
//! Everything in this crate is pure (no process spawning, no networking) so it
//! can be unit-tested quickly on any platform. The Tauri application in
//! `src-tauri` wires these pieces to `yt-dlp` / `ffmpeg` processes and the UI.

pub mod format;
pub mod info;
pub mod preview;
pub mod progress;
pub mod release;
pub mod request;
pub mod timecode;
pub mod tools;

pub use format::OutputFormat;
pub use info::VideoInfo;
pub use progress::{parse_line, OutputLine, Progress};
pub use request::{DownloadRequest, Section};

/// Errors produced by the core crate.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("invalid time value: {0:?}")]
    InvalidTime(String),
    #[error("invalid section: {0}")]
    InvalidSection(String),
    #[error("invalid option: {0}")]
    InvalidOption(String),
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("could not read video information: {0}")]
    InvalidInfo(String),
}

pub type Result<T> = std::result::Result<T, Error>;
