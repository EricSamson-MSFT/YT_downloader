import { formatBytes, formatSpeed } from "./timeline.js";

export function createPreviewController({ invoke, setSource, showMessage, setBusy, onId, toast }) {
  let generation = 0;
  let info;
  let url;
  let cookies;
  let job = null;
  let starting = false;
  const ids = new Set();

  async function stop(id) {
    try {
      await invoke("cancel_download", { id });
    } catch (err) {
      if (String(err).includes("no longer running")) console.info(String(err));
      else toast(`Could not cancel preview: ${err}`, { error: true });
    }
  }

  return {
    reset(nextInfo, nextUrl, nextCookies) {
      generation++;
      if (job != null) void stop(job);
      job = null;
      starting = false;
      info = nextInfo;
      url = nextUrl;
      cookies = nextCookies;
      setBusy(false);
    },
    async prepare() {
      if (!info || starting || job != null) return;
      if (info.isLive) {
        showMessage("Local previews are not available for live streams. You can still download this video.");
        return;
      }
      const current = ++generation;
      starting = true;
      setBusy(true);
      showMessage("Preparing a temporary preview with audio (up to 480p)...");
      try {
        const id = await invoke("start_preview", { url, cookiesFromBrowser: cookies || null });
        ids.add(id);
        if (current !== generation) {
          onId(id);
          void stop(id);
          return;
        }
        job = id;
        onId(id);
      } catch (err) {
        if (current !== generation) return;
        setBusy(false);
        showMessage(`Could not prepare preview: ${err}. You can still download or select times manually.`);
        toast(`Could not prepare preview: ${err}`, { error: true });
      } finally {
        if (current === generation) starting = false;
      }
    },
    cancel() {
      generation++;
      if (job != null) void stop(job);
      job = null;
      starting = false;
      setBusy(false);
      showMessage("Preview cancelled. You can retry or select times manually.");
    },
    handleEvent(payload) {
      if (!ids.has(payload.id)) return false;
      if (payload.id !== job) return true;
      if (payload.kind === "progress") {
        const p = payload.progress;
        const amount = p.percent == null ? formatBytes(p.downloadedBytes || 0) : `${p.percent.toFixed(0)}%`;
        const stream = { video: "video", audio: "audio", audioVideo: "audio and video" }[p.media] || "media";
        showMessage(p.processing ? "Merging and finalizing preview audio and video..."
          : p.percent >= 100 ? `Preview ${stream} downloaded; waiting for the next stream or finalization...`
          : `Downloading preview ${stream}: ${amount} ${formatSpeed(p.speed)}`);
      } else {
        job = null;
        setBusy(false);
        if (payload.kind === "done") {
          const current = generation;
          if (!payload.file) {
            showMessage("Preview preparation finished without a file. Please retry.");
            toast("Preview preparation finished without a file.", { error: true });
            return true;
          }
          invoke("preview_file", { path: payload.file }).then((path) => {
            if (current === generation) {
              setSource(path, payload.frameRate);
              showMessage("Local preview ready with audio.");
            }
          }).catch((err) => {
            if (current === generation) {
              showMessage(`Could not open preview: ${err}`);
              toast(`Could not open preview: ${err}`, { error: true });
            }
          });
        } else {
          showMessage(payload.kind === "failed"
            ? `Preview failed: ${payload.message}. You can retry or select times manually.`
            : "Preview cancelled. You can retry or select times manually.");
        }
      }
      return true;
    },
  };
}
