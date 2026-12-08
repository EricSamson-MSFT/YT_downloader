// Pure helpers shared by the UI (no DOM access) – unit tested in ui/tests.

export const clamp = (value, min, max) => Math.min(max, Math.max(min, value));

/** Formats seconds as `m:ss` / `h:mm:ss`, optionally with tenths (`1:05.3`). */
export function formatTime(seconds, { precise = false, decimals = 1 } = {}) {
  if (!Number.isFinite(seconds) || seconds < 0) seconds = 0;
  const scale = 10 ** decimals;
  const fractionTotal = Math.round(seconds * scale);
  const totalSeconds = precise ? Math.floor(fractionTotal / scale) : Math.floor(seconds);
  const h = Math.floor(totalSeconds / 3600);
  const m = Math.floor((totalSeconds % 3600) / 60);
  const s = totalSeconds % 60;
  const ss = String(s).padStart(2, "0");
  let out = h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
  if (precise) out += `.${String(fractionTotal % scale).padStart(decimals, "0")}`;
  return out;
}

/**
 * Parses `SS`, `MM:SS` or `HH:MM:SS` (with optional fraction) into seconds.
 * Returns `null` for invalid input. Mirrors `ytd_core::timecode::parse`.
 */
export function parseTime(input) {
  const text = String(input ?? "").trim();
  if (!text) return null;
  const parts = text.split(":");
  if (parts.length > 3) return null;
  let total = 0;
  for (let i = 0; i < parts.length; i++) {
    const part = parts[i];
    if (!/^\d+(\.\d*)?$/.test(part)) return null;
    if (i !== parts.length - 1 && part.includes(".")) return null;
    const value = Number(part);
    if (i > 0 && value >= 60) return null;
    total = total * 60 + value;
  }
  return Number.isFinite(total) ? total : null;
}

/** Converts a 0–1 position on the timeline into a time. */
export const timeFromRatio = (ratio, duration) => clamp(ratio, 0, 1) * (duration || 0);

/** Converts a time into a 0–1 position on the timeline. */
export const ratioFromTime = (time, duration) => (duration > 0 ? clamp(time / duration, 0, 1) : 0);

/**
 * Keeps a selection inside the video and at least `minGap` seconds long.
 * `moved` tells which handle the user is dragging ("start" | "end") so the
 * other one stays put whenever possible.
 */
export function normalizeRange(start, end, duration, moved = "end", minGap = 0.5) {
  const max = Math.max(duration || 0, 0);
  const gap = Math.min(minGap, max);
  start = clamp(start, 0, max);
  end = clamp(end, 0, max);
  if (end - start < gap) {
    if (moved === "start") {
      start = clamp(end - gap, 0, max);
      end = Math.max(end, start + gap);
    } else {
      end = clamp(start + gap, 0, max);
      start = Math.min(start, end - gap);
    }
  }
  return { start, end };
}

/** True when the selection covers (practically) the whole video. */
export const isFullRange = (start, end, duration, tolerance = 0.05) =>
  start <= tolerance && end >= (duration || 0) - tolerance;

/** Frame nudges land on the nominal preview frame grid; no preview uses seconds. */
export function nudgeTime(time, direction, { fps = null, frames = 5, shift = false } = {}) {
  if (Number.isFinite(fps) && fps > 0) {
    return (Math.round(time * fps) + direction * (shift ? 1 : frames)) / fps;
  }
  return time + direction * (shift ? 0.1 : 1);
}

export function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes < 0) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (bytes >= 1024 && i < units.length - 1) {
    bytes /= 1024;
    i++;
  }
  return `${bytes.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export const formatSpeed = (bytesPerSecond) =>
  Number.isFinite(bytesPerSecond) && bytesPerSecond > 0 ? `${formatBytes(bytesPerSecond)}/s` : "";

export const formatEta = (seconds) =>
  Number.isFinite(seconds) && seconds >= 0 ? `${formatTime(seconds)} left` : "";
