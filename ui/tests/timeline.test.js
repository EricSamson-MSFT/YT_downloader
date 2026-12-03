import { test } from "node:test";
import assert from "node:assert/strict";
import {
  clamp,
  formatBytes,
  formatEta,
  formatSpeed,
  formatTime,
  isFullRange,
  normalizeRange,
  parseTime,
  ratioFromTime,
  timeFromRatio,
} from "../js/timeline.js";

test("formatTime", () => {
  assert.equal(formatTime(0), "0:00");
  assert.equal(formatTime(75.9), "1:15");
  assert.equal(formatTime(3723), "1:02:03");
  assert.equal(formatTime(75.34, { precise: true }), "1:15.3");
  assert.equal(formatTime(59.96, { precise: true }), "1:00.0");
  assert.equal(formatTime(-3), "0:00");
  assert.equal(formatTime(NaN), "0:00");
});

test("parseTime accepts the same forms as the Rust core", () => {
  assert.equal(parseTime("75"), 75);
  assert.equal(parseTime(" 1:15 "), 75);
  assert.equal(parseTime("1:02:03"), 3723);
  assert.equal(parseTime("0:01.25"), 1.25);
  for (const bad of ["", "abc", "1:2:3:4", "1:60", "1.5:00", "-5", "1::2", ":30", null]) {
    assert.equal(parseTime(bad), null, `${bad} should be rejected`);
  }
  assert.equal(parseTime(formatTime(3723.4, { precise: true })), 3723.4);
});

test("ratio <-> time conversions are clamped", () => {
  assert.equal(timeFromRatio(0.5, 200), 100);
  assert.equal(timeFromRatio(1.5, 200), 200);
  assert.equal(timeFromRatio(-1, 200), 0);
  assert.equal(ratioFromTime(50, 200), 0.25);
  assert.equal(ratioFromTime(500, 200), 1);
  assert.equal(ratioFromTime(10, 0), 0);
  assert.equal(clamp(5, 0, 3), 3);
});

test("normalizeRange keeps a valid, minimum-length selection", () => {
  assert.deepEqual(normalizeRange(10, 20, 100), { start: 10, end: 20 });
  assert.deepEqual(normalizeRange(-5, 500, 100), { start: 0, end: 100 });
  // Dragging start past end pushes start back, end stays.
  assert.deepEqual(normalizeRange(30, 20, 100, "start"), { start: 19.5, end: 20 });
  // Dragging end before start pushes end forward, start stays.
  assert.deepEqual(normalizeRange(30, 20, 100, "end"), { start: 30, end: 30.5 });
  // At the very end of the video the gap is preserved by moving start.
  assert.deepEqual(normalizeRange(100, 100, 100, "end"), { start: 99.5, end: 100 });
  assert.deepEqual(normalizeRange(0, 0, 100, "start"), { start: 0, end: 0.5 });
});

test("isFullRange", () => {
  assert.ok(isFullRange(0, 100, 100));
  assert.ok(!isFullRange(1, 100, 100));
  assert.ok(!isFullRange(0, 90, 100));
});

test("byte, speed and ETA formatting", () => {
  assert.equal(formatBytes(512), "512 B");
  assert.equal(formatBytes(1536), "1.5 KB");
  assert.equal(formatBytes(5 * 1024 * 1024), "5.0 MB");
  assert.equal(formatSpeed(2 * 1024 * 1024), "2.0 MB/s");
  assert.equal(formatSpeed(null), "");
  assert.equal(formatEta(65), "1:05 left");
  assert.equal(formatEta(undefined), "");
});
