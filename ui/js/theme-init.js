// Apply saved appearance before the stylesheet paints; external script for CSP.
(() => {
  function setBackground(color) {
    const html = document.documentElement;
    if (!/^#[0-9a-f]{6}$/i.test(color)) {
      html.style.removeProperty("--custom-bg");
      html.style.removeProperty("--page-text");
      delete html.dataset.background;
      return;
    }
    const channels = color.slice(1).match(/../g).map((hex) => {
      const value = parseInt(hex, 16) / 255;
      return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    });
    const luminance = channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
    html.style.setProperty("--custom-bg", color);
    html.style.setProperty("--page-text", luminance > 0.179 ? "#000000" : "#ffffff");
    html.dataset.background = "custom";
  }
  window.ytdAppearance = { setBackground };
  let theme = "system";
  let background = null;
  try {
    theme = localStorage.getItem("color-scheme") || "system";
    background = localStorage.getItem("background-color");
  } catch (err) {
    console.error("Could not read appearance settings:", err);
  }
  if (!["light", "dark"].includes(theme)) theme = "system";
  document.documentElement.dataset.theme = theme;
  document.querySelector('meta[name="color-scheme"]').content = theme === "system" ? "light dark" : theme;
  setBackground(background);
})();
