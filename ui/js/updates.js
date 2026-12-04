export function initAppUpdates(invoke, toast, root = document) {
  const $ = (id) => root.getElementById(id);

  async function loadVersion() {
    try {
      const version = await invoke("get_app_version");
      $("app-version").textContent = `v${version}`;
      $("settings-version").textContent = `v${version}`;
    } catch (err) {
      $("app-version").textContent = "Version unavailable";
      toast(`Could not read app version: ${err}`, { error: true });
    }
  }

  async function check({ notify = false } = {}) {
    const button = $("check-update-btn");
    if (button.disabled) return;
    button.disabled = true;
    button.textContent = "Checking...";
    try {
      const result = await invoke("check_app_update");
      $("app-update-status").textContent = result.updateAvailable
        ? `v${result.latestVersion} is available.`
        : "You are up to date.";
      $("update-badge").hidden = !result.updateAvailable;
      $("update-banner").hidden = !result.updateAvailable;
      $("settings-release-btn").hidden = !result.updateAvailable;
      if (result.updateAvailable) {
        const message = `YT Downloader v${result.latestVersion} is available. View the release to download it.`;
        $("update-message").textContent = message;
        toast(message);
      } else if (notify) {
        toast("You are up to date.");
      }
    } catch (err) {
      const message = `Update check failed: ${err}`;
      $("app-update-status").textContent = message;
      if (notify) toast(message, { error: true });
      console.error(message);
    } finally {
      button.disabled = false;
      button.textContent = "Check for updates";
    }
  }

  $("check-update-btn").addEventListener("click", () => check({ notify: true }));
  for (const id of ["update-badge", "update-release-btn", "settings-release-btn"]) {
    $(id).addEventListener("click", () =>
      invoke("open_release_page").catch((err) => toast(String(err), { error: true })),
    );
  }
  return Promise.all([loadVersion(), check()]);
}
