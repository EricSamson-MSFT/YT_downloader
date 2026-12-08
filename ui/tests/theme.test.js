import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { initAppearance } from "../js/theme.js";

const bootstrap = readFileSync(new URL("../js/theme-init.js", import.meta.url), "utf8");

function fixture(saved = {}) {
  const values = new Map(Object.entries(saved));
  const properties = new Map();
  const html = {
    dataset: {},
    style: {
      setProperty: (key, value) => properties.set(key, value),
      getPropertyValue: (key) => properties.get(key) || "",
      removeProperty: (key) => properties.delete(key),
    },
  };
  const nodes = new Map();
  const meta = {};
  const root = {
    documentElement: html,
    querySelector: () => meta,
    getElementById(id) {
      if (!nodes.has(id)) nodes.set(id, {
        value: "", options: [{}], listeners: {},
        attributes: {},
        setAttribute(key, value) { this.attributes[key] = value; },
        removeAttribute(key) { delete this.attributes[key]; },
        focus() {},
        addEventListener(event, callback) { this.listeners[event] = callback; },
      });
      return nodes.get(id);
    },
  };
  const system = { matches: false, addEventListener(_event, cb) { this.change = cb; } };
  const errors = [];
  const host = {
    localStorage: {
      getItem: (key) => values.get(key) ?? null,
      setItem: (key, value) => values.set(key, value),
      removeItem: (key) => values.delete(key),
    },
    matchMedia: () => system,
    addEventListener() {},
  };
  runInNewContext(bootstrap, { document: root, window: host, localStorage: host.localStorage, console });
  initAppearance((...args) => errors.push(args), root, host);
  return { html, values, properties, meta, root, host, system, errors, get: root.getElementById.bind(root) };
}

test("saved explicit theme survives OS changes and system choice clears override", () => {
  const f = fixture({ "color-scheme": "dark" });
  assert.equal(f.meta.content, "dark");
  f.system.matches = true;
  f.system.change();
  f.system.matches = false;
  f.system.change();
  assert.equal(f.meta.content, "dark");
  f.get("theme-select").value = "system";
  f.get("theme-select").listeners.change();
  assert.equal(f.meta.content, "light dark");
  assert.equal(f.values.has("color-scheme"), false);
  f.system.matches = true;
  f.system.change();
  assert.match(f.get("theme-select").options[0].textContent, /currently dark/);
});

test("custom background persists, picks readable page text, and resets independently of theme", () => {
  const f = fixture({ "color-scheme": "light", "background-color": "#000000" });
  assert.equal(f.properties.get("--page-text"), "#ffffff");
  f.get("background-color").value = "#ffffff";
  f.get("background-color").listeners.input();
  f.get("background-color").listeners.change();
  assert.equal(f.properties.get("--page-text"), "#000000");
  assert.equal(f.values.get("background-color"), "#ffffff");
  f.get("background-reset").listeners.click();
  assert.equal(f.properties.has("--custom-bg"), false);
  assert.equal(f.values.has("background-color"), false);
  assert.equal(f.meta.content, "light");
});

test("invalid saved appearance cannot inject CSS and falls back to system", () => {
  const f = fixture({ "color-scheme": "invalid", "background-color": "url(https://example.com)" });
  assert.equal(f.meta.content, "light dark");
  assert.equal(f.properties.has("--custom-bg"), false);
});

test("hex entry applies and persists a color without relying on the native picker", () => {
  const f = fixture();
  f.get("background-hex").value = "#245680";
  f.get("background-apply").listeners.click();
  assert.equal(f.properties.get("--custom-bg"), "#245680");
  assert.equal(f.get("background-color").value, "#245680");
  assert.equal(f.values.get("background-color"), "#245680");
  assert.match(f.get("background-value").textContent, /#245680/);
  f.get("background-hex").value = "not a color";
  f.get("background-apply").listeners.click();
  assert.equal(f.values.get("background-color"), "#245680");
  assert.equal(f.get("background-hex").attributes["aria-invalid"], "true");
  assert.match(f.errors[0][0], /#RRGGBB/);
  f.get("background-reset").listeners.click();
  assert.equal(f.properties.has("--custom-bg"), false);
  assert.equal(f.get("background-hex").attributes["aria-invalid"], undefined);
});

test("storage failure reports an error but still applies the selected theme", (t) => {
  t.mock.method(console, "error", () => {});
  const f = fixture();
  f.host.localStorage.setItem = () => { throw new Error("storage blocked"); };
  f.get("theme-select").value = "light";
  f.get("theme-select").listeners.change();
  assert.equal(f.meta.content, "light");
  assert.match(f.errors[0][0], /could not be saved/);
  assert.equal(f.errors[0][1].error, true);
});
