import test from "node:test";
import assert from "node:assert/strict";
import { initAppUpdates } from "../js/updates.js";

function fixture() {
  const nodes = new Map();
  const root = {
    getElementById(id) {
      if (!nodes.has(id)) {
        nodes.set(id, {
          textContent: "",
          hidden: true,
          disabled: false,
          listeners: {},
          addEventListener(event, callback) { this.listeners[event] = callback; },
          click() { return this.listeners.click(); },
        });
      }
      return nodes.get(id);
    },
  };
  const messages = [];
  return { root, get: (id) => root.getElementById(id), messages, toast: (...args) => messages.push(args) };
}

test("startup shows installed version, persistent update notice, and opens release only on click", async () => {
  const f = fixture();
  const calls = [];
  await initAppUpdates(async (cmd) => {
    calls.push(cmd);
    if (cmd === "get_app_version") return "0.1.0";
    if (cmd === "check_app_update") return { latestVersion: "0.2.0", updateAvailable: true };
  }, f.toast, f.root);
  assert.equal(f.get("app-version").textContent, "v0.1.0");
  assert.equal(f.get("settings-version").textContent, "v0.1.0");
  for (const id of ["update-badge", "update-banner", "settings-release-btn"]) {
    assert.equal(f.get(id).hidden, false);
  }
  assert.match(f.get("update-message").textContent, /v0\.2\.0/);
  assert.match(f.messages[0][0], /v0\.2\.0/);
  assert.equal(calls.includes("open_release_page"), false);
  await f.get("update-badge").click();
  assert.equal(calls.at(-1), "open_release_page");
});

test("no update is quiet at startup and manual recheck reports success", async () => {
  const f = fixture();
  await initAppUpdates(async (cmd) => cmd === "get_app_version" ? "0.1.0"
    : { latestVersion: "0.1.0", updateAvailable: false }, f.toast, f.root);
  assert.equal(f.get("update-badge").hidden, true);
  assert.equal(f.get("update-banner").hidden, true);
  assert.equal(f.messages.length, 0);
  await f.get("check-update-btn").click();
  assert.equal(f.messages[0][0], "You are up to date.");
});

test("failed recheck reports an error without removing a known update", async (t) => {
  t.mock.method(console, "error", () => {});
  const f = fixture();
  let offline = false;
  await initAppUpdates(async (cmd) => {
    if (cmd === "get_app_version") return "0.1.0";
    if (offline) throw new Error("offline");
    return { latestVersion: "0.2.0", updateAvailable: true };
  }, f.toast, f.root);
  offline = true;
  await f.get("check-update-btn").click();
  assert.match(f.get("app-update-status").textContent, /Update check failed:.*offline/);
  assert.equal(f.messages.at(-1)[1].error, true);
  assert.equal(f.get("update-banner").hidden, false);
  assert.equal(f.get("check-update-btn").disabled, false);
});

test("slow startup check does not delay version display or allow overlapping checks", async () => {
  const f = fixture();
  let finish;
  let checks = 0;
  const ready = initAppUpdates(async (cmd) => {
    if (cmd === "get_app_version") return "0.1.0";
    checks++;
    return new Promise((resolve) => { finish = resolve; });
  }, f.toast, f.root);
  await Promise.resolve();
  assert.equal(f.get("app-version").textContent, "v0.1.0");
  await f.get("check-update-btn").click();
  assert.equal(checks, 1);
  finish({ latestVersion: "0.1.0", updateAvailable: false });
  await ready;
  assert.equal(f.get("check-update-btn").disabled, false);
});
