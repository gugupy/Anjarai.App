// Anjarai — download page. Theme switch, copy button, and the latest
// release's version and size from GitHub (the page works without it).

document.documentElement.classList.remove("no-js");
document.documentElement.classList.add("js");

// ---------- site theme: System / Light / Dark, shared with the home page ----------
const root = document.documentElement;
const systemDark = matchMedia("(prefers-color-scheme: dark)");
function applySiteTheme(mode) {
  root.dataset.mode = mode;
  root.dataset.theme = mode === "system" ? (systemDark.matches ? "dark" : "light") : mode;
  try { localStorage.setItem("anjarai-theme", mode); } catch {}
  document.querySelectorAll("[data-site-theme]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.siteTheme === mode)));
}
document.querySelectorAll("[data-site-theme]").forEach((btn) => btn.addEventListener("click", () => applySiteTheme(btn.dataset.siteTheme)));
systemDark.addEventListener?.("change", () => { if (root.dataset.mode === "system") applySiteTheme("system"); });
applySiteTheme(root.dataset.mode || "system");

// ---------- grid lines draw in as each section arrives ----------
document.querySelectorAll(".band").forEach((band) => band.classList.add("seen"));

// ---------- copy commands ----------
document.querySelectorAll("[data-copy]").forEach((btn) => {
  btn.addEventListener("click", async () => {
    const text = document.getElementById(btn.dataset.copy).innerText;
    try {
      await navigator.clipboard.writeText(text);
      btn.textContent = "Copied";
    } catch {
      btn.textContent = "Select and copy";
    }
    setTimeout(() => { btn.textContent = "Copy"; }, 1800);
  });
});

// ---------- latest release: version + size under the button ----------
(async () => {
  const meta = document.getElementById("dl-meta");
  try {
    const res = await fetch("https://api.github.com/repos/gugupy/Anjarai.App/releases/latest", {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!res.ok) return;
    const release = await res.json();
    const dmg = release.assets?.find((a) => a.name === "Anjarai-macOS.dmg");
    if (!dmg) return;
    const mb = (dmg.size / 1024 / 1024).toFixed(0);
    const version = release.tag_name.replace(/^v/, "");
    meta.textContent = `Version ${version} · ${mb} MB · macOS 11 or later · Apple silicon and Intel`;
  } catch {
    // Offline or rate-limited: keep the static text.
  }
})();
