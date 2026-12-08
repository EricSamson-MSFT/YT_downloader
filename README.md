# YT Downloader

A simple, elegant and efficient YouTube downloader for Windows, written in **Rust** with **[Tauri 2](https://tauri.app)**.

- 🎬 **Video**: MP4, MKV, WEBM, up to 4K/8K, with a quality picker
- 🎵 **Audio**: MP3, M4A, OPUS, FLAC, WAV, with a bitrate picker
- ✂️ **Download just a section**: drag on the timeline, or play the video and press **Set start** / **Set end** (`I` / `O`) at the playhead
- ⚡ Small native app (~10 MB), several downloads in parallel, live progress, speed and ETA
- 🛡️ **Resilient against YouTube changes**: downloads are done by [yt-dlp](https://github.com/yt-dlp/yt-dlp), which the app installs and **auto-updates** for you. It can optionally use your browser's cookies to get past “confirm you're not a bot” and age checks.

## Using the app

1. Paste a link to load video information. Preview is optional: click **Prepare preview** only when you want to watch or select a section visually.
2. *(Optional)* Pick a section:
   - **Drag** across the timeline to select a range, or drag the white start/end handles.
   - **Click** the timeline to seek, then press **⟦ Set start** / **Set end ⟧** (or `I` / `O`).
   - Type exact times in the *Start* / *End* fields (`1:23`, `1:02:03.5`, `95`, …).
   - **▶ Preview selection** (`P`) plays exactly the selected section; **Reset** (`R`) selects everything.
3. Choose a format, a quality and the destination folder, then click **Download**.
   You can enter an optional **File name** without its extension; leave it blank
   to keep the video title. Download progress is shown once in the bottom
   activity card, including startup, processing, errors, and completion.
   The card includes cancellation and **Show in folder** after completion.
   The button is disabled while a job
   starts, then **Download another** allows parallel downloads.

Keyboard: `Space`/`K` play/pause · `←`/`→` seek 5 s (`Shift` = 1 s) · `I`/`O` set start/end · `P` preview selection · `R` reset.
**Click a start/end handle or Tab to it** to focus it (a focus ring appears).
With a handle focused, `←`/`→` nudge that boundary and seek the preview to it:
- **Seconds mode** (no ready preview): 1 s per press, or 0.1 s with `Shift`.
- **Frames mode** (ready preview with a reported frame rate): use **Handle nudge**
  to choose 1–30 frames per press (default 5), or hold `Shift` for exactly 1 frame.
  Nudging pauses playback. The mode and nominal preview frame rate appear below
  the slider; times show milliseconds so individual frame changes are visible.
  Frame steps use the selected preview stream's frame rate, not the download's
  resolution or frame rate. Variable-frame-rate media uses this nominal grid,
  not an exact per-frame timestamp index. If the preview has no reported frame
  rate, the UI explicitly stays in seconds mode rather than guessing.

**Preview speed** adjusts audio/video playback from **-30% (0.70x)** to
**+30% (1.30x)** in 1% steps. Set it to **0% (1.00x)** for normal speed.
It affects only the preview, including selection playback; downloaded files
and section timestamps are unchanged.

> **Frame-accurate cuts.** By default, sections are cut at the nearest keyframe, which is fast but can be off by a second or two. Turn on *Frame-accurate cuts* to re-encode around the cut points instead (slower).

On first launch the app offers to install **yt-dlp** and **ffmpeg** into `%LOCALAPPDATA%\com.ericsamson.ytdownloader\bin`. You can also put `yt-dlp.exe` / `ffmpeg.exe` next to the app or on your `PATH`.

The installed app version appears beside the app name and in **Settings**. Once
at startup, the app contacts GitHub's public releases API to check for a newer
stable version. An **Update available** badge and persistent banner link to the
release page; nothing is installed automatically. You can also use **Settings →
Check for updates**. Offline, rate-limit, and other check errors appear in
Settings and do not interrupt downloads.

### Appearance and layout

**Settings → Theme** offers **System** (default), **Light**, and **Dark**.
System follows Windows theme changes automatically. For **Main background color**,
click the color swatch to open the native picker. If the picker does not open,
enter a six-digit hex color (for example `#245680`) in the text field and click
**Apply** (or press `Enter`). The color swatch and status text confirm the choice.
Close Settings to see the page background; panels retain readable theme colors.
This changes the page around the panels, not the panels or the Windows title bar;
**Reset background** restores the selected theme's default. Appearance choices
are saved on this PC. Native window decorations follow Windows.

The default window is taller (1120 × 960), with a compact options panel and a
single bottom progress card per download. On smaller screens or at higher
display scaling, scroll to reach all controls; download cards scroll into view
when a download starts.

### Video previews

Previews are manual by default; loading a link never downloads preview media.
Click **Prepare preview** to use a combined stream when available.
If YouTube does not provide a playable combined stream, the app
prepares a temporary MP4 preview with audio using yt-dlp and ffmpeg (up to 480p,
H.264/AAC). **Prepare preview** also lets you retry manually. Preparation
downloads the full low-resolution video before playback; it can take time and
uses temporary disk space. Progress identifies video, audio, and merging/finalization
separately; cancellation is shown below the player.
Preview files are separate from your downloads and kept for the app session.
Live streams cannot use local previews. If preparation fails, the error is shown
and downloading and manual section selection remain available. File paths are
reported with encoding-safe escaping so accented video titles and Windows account
names are preserved.

## Developing in VS Code

### Prerequisites (Windows)

1. [Rust](https://rustup.rs) (stable, MSVC toolchain) and **Visual Studio Build Tools** with the *Desktop development with C++* workload
2. [Node.js](https://nodejs.org) 18+ (only needed for the Tauri CLI and the UI tests)
3. WebView2: already installed on Windows 10/11

See the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for details (and for Linux/macOS).

### Getting started

```powershell
git clone https://github.com/EricSamson-MSFT/YT_downloader
cd YT_downloader
code .            # accept the recommended extensions (rust-analyzer, Tauri, debuggers)
npm install       # installs the Tauri CLI
npm run dev       # starts the app; UI changes in ui/ reload live, Rust changes rebuild
```

| Task | Command / VS Code task |
| --- | --- |
| Run the app in dev mode | `npm run dev` · task **tauri: dev** |
| Build installers (MSI + NSIS) | `npm run build` → `target/release/bundle/` · task **tauri: build installer** |
| Run all tests | `cargo test --workspace` and `npm test` · task **test: all** (`Ctrl+Shift+P` → *Run Test Task*) |
| Lint | `cargo fmt --all` and `cargo clippy --workspace --all-targets` |
| Debug the Rust side | **F5** → *Debug app (Windows, MSVC)* |
| Debug the UI | right-click in the running app → *Inspect* (dev builds) |
| Regenerate icons | edit `app-icon.svg`, then `npm run icons` |

### Project layout

```
crates/ytd-core/     Pure Rust logic, fully unit-tested, no Tauri dependency
  src/request.rs       download options → yt-dlp arguments (formats, sections, cookies)
  src/info.rs          parse `yt-dlp -J` metadata (title, duration, qualities, preview stream)
  src/progress.rs      parse machine-readable progress lines
  src/timecode.rs      parse/format timestamps
  src/tools.rs         locate yt-dlp/ffmpeg, download URLs
src-tauri/           Desktop app (Tauri commands, processes, installers)
  src/main.rs          commands exposed to the UI
  src/download.rs      background yt-dlp jobs, progress events, cancellation
  src/tools.rs         install/update yt-dlp & ffmpeg
  tauri.conf.json      window, CSP, bundling
ui/                  Frontend: plain HTML/CSS/JS, no build step
  js/main.js           UI logic (player, timeline, options, downloads)
  js/timeline.js       pure helpers, tested in ui/tests with `node --test`
```

## Legal

YT Downloader is **free and open-source software**, licensed under Apache-2.0.
It is provided **"as is", without warranties or guarantees**.

You are responsible for understanding what the app does and deciding whether and
how to use it. **To the extent permitted by applicable law**, the author and
contributors are not liable for unexpected behavior, loss, damage, or other
consequences of its use. See the [LICENSE](LICENSE) for the full warranty
disclaimer and limitation of liability.

You must respect **YouTube's Terms of Service and rules**, applicable laws
(including copyright law), and the rights of content owners. Only download
content you are authorized to download.

## License

Apache-2.0, see [LICENSE](LICENSE).
