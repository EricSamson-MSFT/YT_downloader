import test from "node:test";
import assert from "node:assert/strict";
import { createPreviewController } from "../js/preview.js";

function fixture(invoke) {
  const calls = [];
  const sources = [];
  const frameRates = [];
  const messages = [];
  const busy = [];
  const errors = [];
  const controller = createPreviewController({
    async invoke(cmd, args) {
      calls.push({ cmd, args });
      if (invoke) return invoke(cmd, args);
      return cmd === "start_preview" ? 7 : args?.path;
    },
    setSource: (path, fps) => { sources.push(path); frameRates.push(fps); },
    showMessage: (message) => messages.push(message),
    setBusy: (value) => busy.push(value),
    toast: (...args) => errors.push(args),
    onId() {},
  });
  controller.reset({ isLive: false }, "https://www.youtube.com/watch?v=example", "edge");
  return { controller, calls, sources, frameRates, messages, busy, errors };
}

test("local preview downloads with cookies, reports progress, and loads the validated file", async () => {
  const f = fixture();
  await f.controller.prepare();
  assert.deepEqual(f.calls[0], {
    cmd: "start_preview",
    args: { url: "https://www.youtube.com/watch?v=example", cookiesFromBrowser: "edge" },
  });
  assert.equal(f.controller.handleEvent({ id: 8, kind: "done" }), false);
  f.controller.handleEvent({ id: 7, kind: "progress", progress: { percent: 45, speed: 1024 } });
  assert.match(f.messages.at(-1), /45%/);
  f.controller.handleEvent({ id: 7, kind: "done", file: "cached-preview.mp4", frameRate: 24 });
  await new Promise(setImmediate);
  assert.deepEqual(f.sources, ["cached-preview.mp4"]);
  assert.deepEqual(f.frameRates, [24]);
  assert.equal(f.busy.at(-1), false);
});

test("starting a preview twice does not spawn duplicate jobs", async () => {
  const f = fixture();
  await Promise.all([f.controller.prepare(), f.controller.prepare()]);
  assert.equal(f.calls.filter((call) => call.cmd === "start_preview").length, 1);
});

test("loading metadata does not start a preview and stream stages have distinct messages", async () => {
  const f = fixture();
  assert.equal(f.calls.length, 0);
  await f.controller.prepare();
  for (const [media, label] of [["video", "video"], ["audio", "audio"]]) {
    f.controller.handleEvent({ id: 7, kind: "progress", progress: { percent: 50, media } });
    assert.match(f.messages.at(-1), new RegExp(`preview ${label}: 50%`));
    f.controller.handleEvent({ id: 7, kind: "progress", progress: { percent: 100, media } });
    assert.match(f.messages.at(-1), new RegExp(`Preview ${label} downloaded`));
    assert.doesNotMatch(f.messages.at(-1), /Merging/);
  }
  f.controller.handleEvent({ id: 7, kind: "progress", progress: { processing: true } });
  assert.match(f.messages.at(-1), /Merging and finalizing/);
});

test("switching videos cancels pending startup and ignores the old completion", async () => {
  let resolveStart;
  const f = fixture((cmd) => cmd === "start_preview"
    ? new Promise((resolve) => { resolveStart = resolve; }) : undefined);
  const preparing = f.controller.prepare();
  f.controller.reset({ isLive: false }, "https://www.youtube.com/watch?v=new");
  resolveStart(7);
  await preparing;
  assert.ok(f.calls.some((call) => call.cmd === "cancel_download" && call.args.id === 7));
  assert.equal(f.controller.handleEvent({ id: 7, kind: "done", file: "old.mp4" }), true);
  assert.deepEqual(f.sources, []);
});

test("cancelling while a completed file is validated prevents stale playback", async () => {
  let resolveFile;
  const f = fixture((cmd) => cmd === "start_preview" ? 7
    : new Promise((resolve) => { resolveFile = resolve; }));
  await f.controller.prepare();
  f.controller.handleEvent({ id: 7, kind: "done", file: "old.mp4" });
  f.controller.cancel();
  resolveFile("old.mp4");
  await new Promise(setImmediate);
  assert.deepEqual(f.sources, []);
  assert.equal(f.busy.at(-1), false);
});

test("preparation errors remain actionable and live streams never start a full download", async () => {
  const f = fixture(() => { throw new Error("ffmpeg is required"); });
  await f.controller.prepare();
  assert.match(f.messages.at(-1), /ffmpeg is required/);
  assert.equal(f.errors[0][1].error, true);
  assert.equal(f.busy.at(-1), false);
  f.controller.reset({ isLive: true }, "https://www.youtube.com/watch?v=live");
  await f.controller.prepare();
  assert.equal(f.calls.length, 1);
  assert.match(f.messages.at(-1), /not available for live streams/);
});

test("failed downloads and missing output files do not enable playback", async () => {
  const f = fixture();
  await f.controller.prepare();
  f.controller.handleEvent({ id: 7, kind: "failed", message: "No compatible formats" });
  assert.match(f.messages.at(-1), /No compatible formats/);
  assert.equal(f.busy.at(-1), false);
  await f.controller.prepare();
  f.controller.handleEvent({ id: 7, kind: "done" });
  assert.equal(f.sources.length, 0);
  assert.match(f.errors.at(-1)[0], /without a file/);
});
