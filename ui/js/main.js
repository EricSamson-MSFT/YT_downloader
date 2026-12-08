import {
  formatBytes,
  formatEta,
  formatSpeed,
  formatTime,
  isFullRange,
  normalizeRange,
  nudgeTime,
  parseTime,
  ratioFromTime,
  timeFromRatio,
} from "./timeline.js";
import { initAppUpdates } from "./updates.js";
import { createPreviewController } from "./preview.js";
import { initAppearance } from "./theme.js";

const tauri = window.__TAURI__;
const invoke = (cmd, args) => tauri.core.invoke(cmd, args);
const listen = (event, cb) => tauri.event.listen(event, cb);

const $ = (id) => document.getElementById(id);
const AUDIO_FORMATS = new Set(["mp3", "m4a", "opus", "flac", "wav"]);
const AUTO_UPDATE_DAYS = 3;

const prefs = {
  load() {
    try {
      return JSON.parse(localStorage.getItem("prefs") || "{}");
    } catch {
      return {};
    }
  },
  save() {
    const { format, maxHeight, bitrate, precise, outputDir, cookies } = state;
    localStorage.setItem(
      "prefs",
      JSON.stringify({ format, maxHeight, bitrate, precise, outputDir, cookies }),
    );
  },
};

const saved = prefs.load();
const state = {
  env: null,
  info: null,
  url: "",
  duration: 0,
  start: 0,
  end: 0,
  cursor: 0, // playhead when no preview video is available
  sectionEnabled: false,
  previewUntil: null,
  previewReady: false,
  previewFps: null,
  frameStep: 5,
  speedPercent: 0,
  format: saved.format || "mp4",
  maxHeight: saved.maxHeight ?? 1080,
  bitrate: saved.bitrate ?? "",
  precise: !!saved.precise,
  outputDir: saved.outputDir || "",
  cookies: saved.cookies || "",
};

const video = $("video");
const hasPreview = () => !video.hidden && !!video.getAttribute("src") && !video.error;
const frameRate = () => state.previewReady && hasPreview() && Number.isFinite(state.previewFps) && state.previewFps > 0
  ? state.previewFps : null;
const preciseTime = (time) => formatTime(time, { precise: true, decimals: frameRate() ? 3 : 1 });
let localPreviewAttempted = false;
const previewController = createPreviewController({
  invoke,
  toast,
  setSource(path, fps) {
    usePreviewSource(tauri.core.convertFileSrc(path), fps);
  },
  showMessage(message) {
    $("preview-status").textContent = message;
    if (video.hidden) $("player-note").textContent = message;
  },
  setBusy(busy) {
    $("prepare-preview").disabled = busy;
    $("cancel-preview").hidden = !busy;
  },
  onId(id) {
    for (const payload of pending.get(id) || []) previewController.handleEvent(payload);
    pending.delete(id);
  },
});

function prepareLocalPreview() {
  localPreviewAttempted = true;
  return previewController.prepare();
}

$("prepare-preview").addEventListener("click", () => {
  $("preview-status").textContent = "Loading preview...";
  if (state.info?.previewUrl && !localPreviewAttempted) usePreviewSource(state.info.previewUrl, state.info.previewFps);
  else void prepareLocalPreview();
});
$("cancel-preview").addEventListener("click", () => {
  previewController.cancel();
  video.removeAttribute("src");
  video.load();
  showPosterFallback("Preview cancelled. You can retry or select times manually.");
});

/* ---------------- Toasts ---------------- */
let toastTimer;
function toast(message, { error = false, ms = 4500 } = {}) {
  const el = $("toast");
  el.textContent = message;
  el.classList.toggle("error", error);
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.hidden = true), error ? ms + 3000 : ms);
}

/* ---------------- Environment / setup ---------------- */
function describeTool(status, name) {
  if (!status?.path) return `${name} not found`;
  return `${status.version || "installed"} · ${status.managed ? "managed by app" : status.path}`;
}

function renderEnv() {
  const { ytdlp, ffmpeg, canInstallFfmpeg } = state.env;
  $("ytdlp-status").textContent = describeTool(ytdlp, "yt-dlp");
  $("ffmpeg-status").textContent = describeTool(ffmpeg, "ffmpeg");
  $("ytdlp-btn").textContent = ytdlp.path ? "Update" : "Install";
  $("ffmpeg-btn").textContent = ffmpeg.path ? "Reinstall" : "Install";
  $("ffmpeg-btn").hidden = !canInstallFfmpeg;

  const missing = [!ytdlp.path && "yt-dlp", !ffmpeg.path && "ffmpeg"].filter(Boolean);
  $("setup-banner").hidden = missing.length === 0;
  if (missing.length) {
    const auto = canInstallFfmpeg || !missing.includes("ffmpeg");
    $("setup-text").textContent = auto
      ? `${missing.join(" and ")} ${missing.length > 1 ? "are" : "is"} needed to download videos. It only takes a moment.`
      : "ffmpeg is needed to merge and convert files. Please install it with your package manager.";
    $("setup-btn").hidden = !auto;
  }
}

async function refreshEnv() {
  state.env = await invoke("get_environment");
  if (!state.outputDir && state.env.downloadDir) state.outputDir = state.env.downloadDir;
  renderFolder();
  renderEnv();
}

async function installTool(tool, button) {
  const command = tool === "ffmpeg" ? "install_ffmpeg" : "install_ytdlp";
  const original = button?.textContent;
  if (button) button.disabled = true;
  try {
    await invoke(command);
    await refreshEnv();
    return true;
  } catch (err) {
    toast(`Could not install ${tool}: ${err}`, { error: true });
    return false;
  } finally {
    if (button) {
      button.disabled = false;
      if (button.textContent.endsWith("%") || button.textContent.endsWith("…")) button.textContent = original;
    }
    renderEnv();
  }
}

let activeToolButton = null;
listen("tool-progress", ({ payload }) => {
  if (!activeToolButton) return;
  const pct = payload.percent == null ? "" : ` ${Math.round(payload.percent)}%`;
  activeToolButton.textContent = `Downloading ${payload.tool}…${pct}`;
});

async function runInstall(tool, button) {
  activeToolButton = button;
  try {
    return await installTool(tool, button);
  } finally {
    activeToolButton = null;
  }
}

$("setup-btn").addEventListener("click", async () => {
  const btn = $("setup-btn");
  if (!state.env.ytdlp.path && !(await runInstall("yt-dlp", btn))) return;
  if (!state.env.ffmpeg.path && state.env.canInstallFfmpeg && !(await runInstall("ffmpeg", btn))) return;
  btn.textContent = "Install components";
  toast("All set! Paste a link to get started.");
});
$("ytdlp-btn").addEventListener("click", async () => {
  if (await runInstall("yt-dlp", $("ytdlp-btn"))) toast("yt-dlp is up to date.");
});
$("ffmpeg-btn").addEventListener("click", async () => {
  if (await runInstall("ffmpeg", $("ffmpeg-btn"))) toast("ffmpeg installed.");
});

/* ---------------- Settings drawer ---------------- */
$("settings-btn").addEventListener("click", () => ($("settings").hidden = false));
$("settings-close").addEventListener("click", () => ($("settings").hidden = true));
$("settings").addEventListener("click", (e) => {
  if (e.target === $("settings")) $("settings").hidden = true;
});
$("cookies-select").addEventListener("change", (e) => {
  state.cookies = e.target.value;
  prefs.save();
});

function renderBrowsers() {
  const select = $("cookies-select");
  for (const browser of state.env.browsers) {
    const opt = document.createElement("option");
    opt.value = browser;
    opt.textContent = browser[0].toUpperCase() + browser.slice(1);
    select.append(opt);
  }
  select.value = state.env.browsers.includes(state.cookies) ? state.cookies : "";
}

/* ---------------- Loading a video ---------------- */
async function loadVideo(url) {
  url = url.trim();
  if (!url) return;
  const btn = $("fetch-btn");
  btn.classList.add("loading");
  btn.disabled = true;
  try {
    const info = await invoke("fetch_info", { url, cookiesFromBrowser: state.cookies || null });
    showVideo(url, info);
  } catch (err) {
    const msg = String(err);
    const hint = /bot|sign in/i.test(msg)
      ? "\n\nTip: choose a browser under Settings → “Use cookies from browser”."
      : /unsupported|unable to extract|nsig|signature/i.test(msg)
        ? "\n\nTip: update yt-dlp in Settings — YouTube may have changed something."
        : "";
    toast(msg + hint, { error: true });
  } finally {
    btn.classList.remove("loading");
    btn.disabled = false;
  }
}

function showVideo(url, info) {
  previewController.reset(info, url, state.cookies);
  localPreviewAttempted = false;
  state.url = url;
  state.info = info;
  state.duration = info.duration || 0;
  state.start = 0;
  state.end = state.duration;
  state.cursor = 0;
  state.sectionEnabled = false;
  state.previewUntil = null;

  $("empty-state").hidden = true;
  $("editor").hidden = false;
  $("video-title").textContent = info.title;
  $("video-title").title = info.title;
  $("file-name").value = "";
  $("video-sub").textContent = [info.uploader, info.duration ? formatTime(info.duration) : info.isLive ? "Live" : null]
    .filter(Boolean)
    .join(" · ");

  video.pause();
  video.removeAttribute("src");
  video.load();
  const message = "Preview is optional. Click Prepare preview when needed, or download without it.";
  $("preview-status").textContent = message;
  $("prepare-preview").disabled = false;
  showPosterFallback(message);

  renderQualities();
  renderAll();
}

function usePreviewSource(source, fps) {
  video.pause();
  state.previewReady = false;
  state.previewFps = fps;
  video.src = source;
  video.poster = state.info?.thumbnail || "";
  video.hidden = false;
  $("poster").hidden = true;
  $("player-note").hidden = true;
  $("big-play").hidden = false;
  video.load();
  renderEditingControls();
}

function showPosterFallback(message = "The remote preview stream is unavailable. Preparing a local preview with audio...") {
  video.pause();
  state.previewReady = false;
  state.previewFps = null;
  video.hidden = true;
  $("play-btn").disabled = true;
  $("preview-sel").disabled = true;
  $("big-play").hidden = true;
  $("poster").hidden = !state.info?.thumbnail;
  if (state.info?.thumbnail) $("poster").src = state.info.thumbnail;
  $("player-note").hidden = false;
  $("player-note").textContent = message;
  renderEditingControls();
  renderSelection();
}

video.addEventListener("error", () => {
  if (!state.info || !video.getAttribute("src")) return;
  const code = video.error?.code;
  console.error(`Preview media error ${code}: ${video.error?.message || "unknown error"}`);
  showPosterFallback();
  if (!localPreviewAttempted) void prepareLocalPreview();
  else {
    const message = `The preview could not be played (media error ${code}). Try preparing it again or select times manually.`;
    $("preview-status").textContent = message;
    $("player-note").textContent = message;
    toast(message, { error: true });
  }
});
video.addEventListener("canplay", () => {
  if (!hasPreview()) return;
  state.previewReady = true;
  $("play-btn").disabled = false;
  $("preview-sel").disabled = false;
  if (!localPreviewAttempted) $("preview-status").textContent = "Streaming preview ready.";
  renderEditingControls();
  renderSelection();
});
video.addEventListener("loadedmetadata", () => {
  if (!state.duration && Number.isFinite(video.duration)) {
    state.duration = video.duration;
    state.end = video.duration;
    renderAll();
  }
});

$("url-form").addEventListener("submit", (e) => {
  e.preventDefault();
  loadVideo($("url-input").value);
});
$("url-input").addEventListener("paste", () => {
  // Load automatically once the pasted text lands in the field.
  setTimeout(() => loadVideo($("url-input").value), 0);
});
$("paste-btn").addEventListener("click", async () => {
  try {
    const text = await navigator.clipboard.readText();
    $("url-input").value = text.trim();
    loadVideo(text);
  } catch {
    $("url-input").focus();
    toast("Press Ctrl+V to paste the link.");
  }
});

/* ---------------- Playback ---------------- */
const currentTime = () => (hasPreview() ? video.currentTime : state.cursor);

function renderEditingControls() {
  const fps = frameRate();
  $("frame-step").disabled = !fps;
  $("frame-step-value").textContent = `${state.frameStep} frame${state.frameStep === 1 ? "" : "s"}`;
  $("frame-step").setAttribute("aria-valuetext", $("frame-step-value").textContent);
  $("nudge-help").textContent = fps
    ? `Frames mode (${fps.toFixed(3).replace(/\.?0+$/, "")} fps, nominal). Click a handle or Tab to it, then Left/Right: ${state.frameStep} frames; Shift: 1 frame.`
    : `Seconds mode${state.previewReady ? " (preview frame rate unavailable)" : " (no ready preview)"}. Click a handle or Tab to it, then Left/Right: 1 s; Shift: 0.1 s.`;
  $("playback-speed").disabled = !state.previewReady || !hasPreview();
  const rate = 1 + state.speedPercent / 100;
  const speedText = `${state.speedPercent > 0 ? "+" : ""}${state.speedPercent}% (${rate.toFixed(2)}x)`;
  $("playback-speed-value").textContent = speedText;
  $("playback-speed").setAttribute("aria-valuetext", speedText);
  video.defaultPlaybackRate = rate;
  video.playbackRate = rate;
}

$("frame-step").addEventListener("input", (event) => {
  state.frameStep = Number(event.target.value);
  renderEditingControls();
});
$("playback-speed").addEventListener("input", (event) => {
  state.speedPercent = Number(event.target.value);
  renderEditingControls();
});

function seek(time) {
  time = Math.min(Math.max(time, 0), state.duration);
  if (hasPreview()) video.currentTime = time;
  state.cursor = time;
  renderPlayhead();
}

function togglePlay() {
  if (!hasPreview()) return;
  state.previewUntil = null;
  if (video.paused) video.play().catch(reportPlaybackError);
  else video.pause();
}

function previewSelection() {
  if (!hasPreview()) return;
  seek(state.start);
  state.previewUntil = state.end;
  video.play().catch(reportPlaybackError);
}

function reportPlaybackError(err) {
  if (err.name === "AbortError") return;
  toast(`Could not play preview: ${err.message}`, { error: true });
}

function tick() {
  if (state.previewUntil != null && video.currentTime >= state.previewUntil) {
    video.pause();
    state.previewUntil = null;
  }
  renderPlayhead();
  if (!video.paused) requestAnimationFrame(tick);
}

video.addEventListener("play", () => {
  document.querySelector(".player").classList.add("playing");
  $("play-btn").classList.add("is-playing");
  requestAnimationFrame(tick);
});
video.addEventListener("pause", () => {
  document.querySelector(".player").classList.remove("playing");
  $("play-btn").classList.remove("is-playing");
  renderPlayhead();
});
video.addEventListener("seeked", renderPlayhead);
video.addEventListener("click", togglePlay);
$("big-play").addEventListener("click", togglePlay);
$("play-btn").addEventListener("click", togglePlay);
$("preview-sel").addEventListener("click", previewSelection);

/* ---------------- Section selection ---------------- */
function setRange(start, end, moved) {
  const fps = frameRate();
  const r = normalizeRange(start, end, state.duration, moved, fps ? 1 / fps : 0.5);
  state.start = r.start;
  state.end = r.end;
  state.sectionEnabled = !isFullRange(r.start, r.end, state.duration, fps ? Math.min(0.05, 0.5 / fps) : 0.05);
  renderSelection();
}

const markIn = () => setRange(currentTime(), state.end, "start");
const markOut = () => setRange(state.start, currentTime(), "end");
const resetRange = () => setRange(0, state.duration, "end");

$("mark-in").addEventListener("click", markIn);
$("mark-out").addEventListener("click", markOut);
$("reset-sel").addEventListener("click", resetRange);

$("section-toggle").addEventListener("change", (e) => {
  state.sectionEnabled = e.target.checked;
  renderSelection();
});

for (const [id, which] of [["start-input", "start"], ["end-input", "end"]]) {
  const input = $(id);
  const commit = () => {
    const t = parseTime(input.value);
    if (t == null) {
      input.classList.add("invalid");
      return;
    }
    input.classList.remove("invalid");
    if (which === "start") setRange(t, state.end, "start");
    else setRange(state.start, t, "end");
    seek(which === "start" ? state.start : state.end);
  };
  input.addEventListener("change", commit);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") input.blur();
    if (e.key === "Escape") {
      input.classList.remove("invalid");
      renderSelection();
      input.blur();
    }
  });
}

/* Timeline: click = seek, drag on track = select a section, drag handles = adjust. */
const timeline = $("timeline");
const ratioAt = (clientX) => {
  const rect = timeline.getBoundingClientRect();
  return (clientX - rect.left) / rect.width;
};
const timeAt = (clientX) => timeFromRatio(ratioAt(clientX), state.duration);

let drag = null;
timeline.addEventListener("pointerdown", (e) => {
  if (!state.duration || e.button !== 0) return;
  const handle = e.target.closest(".handle");
  (handle || timeline).focus({ preventScroll: true });
  timeline.setPointerCapture(e.pointerId);
  if (handle) {
    drag = { mode: handle.id === "handle-start" ? "start" : "end", handle };
    handle.classList.add("dragging");
  } else {
    drag = { mode: "track", originX: e.clientX, originTime: timeAt(e.clientX), selecting: false };
    seek(drag.originTime);
  }
  e.preventDefault();
});

timeline.addEventListener("pointermove", (e) => {
  const t = timeAt(e.clientX);
  const hover = $("hover-time");
  hover.hidden = !state.duration;
  hover.style.left = `${ratioFromTime(t, state.duration) * 100}%`;
  hover.textContent = formatTime(t, { precise: true });
  if (!drag) return;

  if (drag.mode === "start") setRange(t, state.end, "start");
  else if (drag.mode === "end") setRange(state.start, t, "end");
  else {
    if (!drag.selecting && Math.abs(e.clientX - drag.originX) < 5) return;
    drag.selecting = true;
    const [a, b] = t < drag.originTime ? [t, drag.originTime] : [drag.originTime, t];
    setRange(a, b, t < drag.originTime ? "start" : "end");
  }
  if (drag.mode !== "track") seek(t);
});

const endDrag = () => {
  drag?.handle?.classList.remove("dragging");
  drag = null;
};
timeline.addEventListener("pointerup", endDrag);
timeline.addEventListener("pointercancel", endDrag);
timeline.addEventListener("pointerleave", () => {
  if (!drag) $("hover-time").hidden = true;
});

for (const [id, which] of [["handle-start", "start"], ["handle-end", "end"]]) {
  $(id).addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || !state.duration) return;
    const direction = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    if (!direction) return;
    e.preventDefault();
    e.stopPropagation();
    video.pause();
    state.previewUntil = null;
    const next = nudgeTime(state[which], direction, { fps: frameRate(), frames: state.frameStep, shift: e.shiftKey });
    if (which === "start") setRange(next, state.end, "start");
    else setRange(state.start, next, "end");
    seek(which === "start" ? state.start : state.end);
  });
}

/* Global shortcuts (ignored while typing in a field). */
document.addEventListener("keydown", (e) => {
  if (!state.info || !$("settings").hidden || e.ctrlKey || e.metaKey || e.altKey) return;
  const target = e.target instanceof Element ? e.target : document.body;
  if (target.closest("input, select, textarea")) return;
  const key = e.key.toLowerCase();
  const actions = {
    " ": togglePlay,
    k: togglePlay,
    i: markIn,
    o: markOut,
    p: previewSelection,
    r: resetRange,
    arrowleft: () => seek(currentTime() - (e.shiftKey ? 1 : 5)),
    arrowright: () => seek(currentTime() + (e.shiftKey ? 1 : 5)),
  };
  if (actions[key] && !target.closest(".handle")) {
    e.preventDefault();
    actions[key]();
  }
});

/* ---------------- Format & options ---------------- */
function renderFormats() {
  document.querySelectorAll(".segmented button").forEach((b) => {
    b.classList.toggle("active", b.dataset.format === state.format);
  });
  const audio = AUDIO_FORMATS.has(state.format);
  $("quality-field").hidden = audio;
  $("bitrate-field").hidden = !audio || state.format === "flac" || state.format === "wav";
}

document.querySelectorAll(".segmented button").forEach((b) =>
  b.addEventListener("click", () => {
    state.format = b.dataset.format;
    prefs.save();
    renderFormats();
  }),
);

const qualityLabel = (h) =>
  ({ 4320: "4320p (8K)", 2160: "2160p (4K)", 1440: "1440p (2K)", 1080: "1080p (Full HD)", 720: "720p (HD)" })[h] ||
  `${h}p`;

function renderQualities() {
  const select = $("quality-select");
  select.replaceChildren();
  const best = document.createElement("option");
  best.value = "";
  best.textContent = "Best available";
  select.append(best);
  const heights = (state.info?.heights || []).filter((h) => h >= 144);
  for (const h of heights) {
    const opt = document.createElement("option");
    opt.value = String(h);
    opt.textContent = qualityLabel(h);
    select.append(opt);
  }
  // Highest available height that does not exceed the saved preference.
  const pick = state.maxHeight ? heights.find((h) => h <= state.maxHeight) : null;
  select.value = pick ? String(pick) : "";
}
$("quality-select").addEventListener("change", (e) => {
  state.maxHeight = e.target.value ? Number(e.target.value) : null;
  prefs.save();
});
$("bitrate-select").addEventListener("change", (e) => {
  state.bitrate = e.target.value;
  prefs.save();
});
$("precise-toggle").addEventListener("change", (e) => {
  state.precise = e.target.checked;
  prefs.save();
});

function renderFolder() {
  $("folder-path").textContent = state.outputDir || "Choose a folder…";
  $("folder-path").title = state.outputDir;
}
$("folder-btn").addEventListener("click", async () => {
  const dir = await invoke("pick_folder", { current: state.outputDir || null });
  if (dir) {
    state.outputDir = dir;
    prefs.save();
    renderFolder();
  }
});
$("folder-path").addEventListener("click", () => {
  if (state.outputDir) invoke("open_folder", { path: state.outputDir }).catch((e) => toast(String(e), { error: true }));
});

/* ---------------- Rendering ---------------- */
function renderPlayhead() {
  const t = currentTime();
  $("playhead").style.left = `${ratioFromTime(t, state.duration) * 100}%`;
  $("current-time").textContent = preciseTime(t);
}

function renderSelection() {
  const { start, end, duration } = state;
  const a = ratioFromTime(start, duration) * 100;
  const b = ratioFromTime(end, duration) * 100;
  $("selection").style.left = `${a}%`;
  $("selection").style.width = `${b - a}%`;
  $("selection").style.opacity = state.sectionEnabled ? "1" : "0.35";
  $("handle-start").style.left = `${a}%`;
  $("handle-end").style.left = `${b}%`;
  for (const [id, value] of [["handle-start", start], ["handle-end", end]]) {
    $(id).setAttribute("aria-valuemin", "0");
    $(id).setAttribute("aria-valuemax", String(duration));
    $(id).setAttribute("aria-valuenow", String(value));
    $(id).setAttribute("aria-valuetext", preciseTime(value));
    $(id).setAttribute("aria-describedby", "nudge-help");
  }
  for (const [id, value] of [["start-input", start], ["end-input", end]]) {
    if (document.activeElement !== $(id)) {
      $(id).value = preciseTime(value);
      $(id).classList.remove("invalid");
    }
  }
  $("range-length").textContent = `Selection: ${preciseTime(end - start)}`;
  $("section-toggle").checked = state.sectionEnabled;
  $("section-summary").textContent = state.sectionEnabled
    ? `(${formatTime(start)} – ${formatTime(end)})`
    : "";
}

function renderAll() {
  $("duration").textContent = formatTime(state.duration);
  $("precise-toggle").checked = state.precise;
  $("bitrate-select").value = state.bitrate;
  renderFormats();
  renderSelection();
  renderPlayhead();
}

/* ---------------- Downloads ---------------- */
const items = new Map();
const pending = new Map();
let startingDownload = false;

function renderDownloadButton() {
  $("download-btn").disabled = startingDownload;
  $("download-btn").lastChild.textContent = startingDownload ? " Starting download..." :
    [...items.values()].some((item) => !item.finished) ? " Download another" : " Download";
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function addDownloadItem(id, info, request) {
  const li = el("li", "dl-item glass");
  const thumb = el("img", "dl-thumb");
  thumb.alt = "";
  if (info.thumbnail) thumb.src = info.thumbnail;
  const body = el("div", "dl-body");
  const tags = el("div", "dl-tags");
  tags.append(el("span", "tag", request.format.toUpperCase()));
  if (request.maxHeight && !AUDIO_FORMATS.has(request.format)) tags.append(el("span", "tag", `${request.maxHeight}p`));
  if (request.section) tags.append(el("span", "tag", `${formatTime(request.section.start)} – ${formatTime(request.section.end)}`));
  const bar = el("progress", "bar");
  bar.max = 100;
  bar.setAttribute("aria-label", `Download progress: ${info.title}`);
  const status = el("div", "dl-status", "Starting…");
  body.append(el("div", "dl-title", request.fileName || info.title), tags, bar, status);

  const actions = el("div", "dl-actions");
  const cancel = el("button", "btn ghost small", "Cancel");
  cancel.disabled = true;
  cancel.addEventListener("click", () => invoke("cancel_download", { id: item.id })
    .catch((err) => toast(`Could not cancel download: ${err}`, { error: true })));
  actions.append(cancel);

  li.append(thumb, body, actions);
  $("download-list").prepend(li);
  $("downloads").hidden = false;
  const item = { id, li, bar, status, actions, cancel };
  items.set(id, item);
  renderDownloadButton();
  li.scrollIntoView({ block: "nearest" });
  return item;
}

function finishItem(item, cls, message) {
  item.li.classList.add(cls);
  item.finished = true;
  item.bar.value = cls === "done" ? 100 : 0;
  item.status.setAttribute("role", "status");
  item.status.textContent = message;
  item.cancel.remove();
  renderDownloadButton();
}

listen("download-event", ({ payload }) => handleDownloadEvent(payload));

function handleDownloadEvent(payload) {
  if (previewController.handleEvent(payload)) return;
  const item = items.get(payload.id);
  if (!item) {
    if (!pending.has(payload.id)) pending.set(payload.id, []);
    pending.get(payload.id).push(payload);
    return;
  }
  switch (payload.kind) {
    case "progress": {
      const p = payload.progress;
      const percent = p.processing ? null : p.percent;
      if (percent == null) item.bar.removeAttribute("value");
      else item.bar.value = percent;
      const stream = { video: "video", audio: "audio", audioVideo: "audio and video" }[p.media] || "media";
      const parts = [
        p.percent != null ? `${p.percent.toFixed(1)}%` : "Downloading",
        p.totalBytes ? `of ${formatBytes(p.totalBytes)}` : p.downloadedBytes ? formatBytes(p.downloadedBytes) : "",
        formatSpeed(p.speed),
        formatEta(p.eta),
      ];
      item.status.textContent = p.processing ? "Merging / converting / finalizing..."
        : `Downloading ${stream} · ${parts.filter(Boolean).join(" · ")}`;
      break;
    }
    case "done": {
      finishItem(item, "done", payload.file ? `Saved · ${payload.file}` : "Done");
      item.status.title = payload.file || "";
      if (payload.file) {
        const show = el("button", "btn ghost small", "Show in folder");
        show.addEventListener("click", () =>
          invoke("reveal_file", { path: payload.file }).catch((e) => toast(String(e), { error: true })),
        );
        item.actions.append(show);
      }
      break;
    }
    case "failed":
      finishItem(item, "failed", payload.message);
      break;
    case "cancelled":
      finishItem(item, "failed", "Cancelled");
      break;
  }
}

$("download-btn").addEventListener("click", async () => {
  if (!state.info || startingDownload) return;
  if (!state.outputDir) {
    toast("Choose a folder to save to first.", { error: true });
    return;
  }
  const audio = AUDIO_FORMATS.has(state.format);
  const request = {
    url: state.url,
    outputDir: state.outputDir,
    fileName: $("file-name").value || null,
    format: state.format,
    maxHeight: audio ? null : Number($("quality-select").value) || null,
    audioBitrate: audio && state.bitrate ? Number(state.bitrate) : null,
    section: state.sectionEnabled && state.duration ? { start: state.start, end: state.end } : null,
    preciseCuts: state.precise,
    cookiesFromBrowser: state.cookies || null,
  };
  const info = state.info;
  startingDownload = true;
  renderDownloadButton();
  const startingId = Symbol("starting download");
  const item = addDownloadItem(startingId, info, request);
  try {
    const id = await invoke("start_download", { request });
    items.delete(startingId);
    item.id = id;
    item.cancel.disabled = false;
    items.set(id, item);
    // Replay events that arrived while the process was starting.
    for (const payload of pending.get(id) || []) handleDownloadEvent(payload);
    pending.delete(id);
  } catch (err) {
    finishItem(item, "failed", `Could not start download: ${err}`);
    toast(String(err), { error: true });
  } finally {
    startingDownload = false;
    renderDownloadButton();
  }
});

/* ---------------- Startup ---------------- */
async function init() {
  initAppearance(toast);
  renderFolder();
  renderFormats();
  void initAppUpdates(invoke, toast);
  try {
    await refreshEnv();
    renderBrowsers();
    const { ytdlp } = state.env;
    if (ytdlp.managed && ytdlp.ageDays != null && ytdlp.ageDays >= AUTO_UPDATE_DAYS) {
      // Quietly keep yt-dlp fresh – YouTube changes often.
      invoke("install_ytdlp").then(refreshEnv).catch(() => {});
    }
  } catch (err) {
    toast(`Startup failed: ${err}`, { error: true });
  }
  $("url-input").focus();
}

init();
