export function initAppearance(toast, root = document, host = window) {
  const html = root.documentElement;
  const theme = root.getElementById("theme-select");
  const background = root.getElementById("background-color");
  const reset = root.getElementById("background-reset");
  const system = host.matchMedia("(prefers-color-scheme: dark)");
  const meta = root.querySelector('meta[name="color-scheme"]');

  function render() {
    theme.value = html.dataset.theme || "system";
    theme.options[0].textContent = `System (currently ${system.matches ? "dark" : "light"})`;
    background.value = html.style.getPropertyValue("--custom-bg") ||
      (theme.value === "dark" || (theme.value === "system" && system.matches) ? "#0b0b12" : "#f3f4f8");
    reset.disabled = html.dataset.background !== "custom";
  }

  function persist(key, value) {
    try {
      if (value == null) host.localStorage.removeItem(key);
      else host.localStorage.setItem(key, value);
    } catch (err) {
      console.error("Could not save appearance settings:", err);
      toast(`Appearance changed, but could not be saved: ${err}`, { error: true });
    }
  }

  theme.addEventListener("change", () => {
    html.dataset.theme = theme.value;
    meta.content = theme.value === "system" ? "light dark" : theme.value;
    persist("color-scheme", theme.value === "system" ? null : theme.value);
    render();
  });
  background.addEventListener("input", () => {
    const color = background.value;
    if (!/^#[0-9a-f]{6}$/i.test(color)) return;
    host.ytdAppearance.setBackground(color);
    render();
  });
  background.addEventListener("change", () => persist("background-color", background.value));
  reset.addEventListener("click", () => {
    host.ytdAppearance.setBackground(null);
    persist("background-color", null);
    render();
  });
  system.addEventListener("change", render);
  host.addEventListener("storage", (event) => {
    if (event.key === "color-scheme" || event.key === "background-color" || event.key == null) host.location.reload();
  });
  render();
}
