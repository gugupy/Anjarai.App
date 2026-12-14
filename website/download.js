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

// ---------- releases: version + size, and a beta if there's a newer one ----------
// The main button links to releases/latest/download/..., which GitHub resolves
// to the newest stable release (pre-releases are never "latest"). Betas are
// GitHub pre-releases, so they are found through the API and offered below.
// Without the API (offline, rate-limited) the page keeps its static links.
const ASSET = "Anjarai-macOS.dmg";
const REQS = "macOS 11 or later · Apple silicon and Intel";
const $ = (id) => document.getElementById(id);
const sizeOf = (asset) => `${(asset.size / 1024 / 1024).toFixed(0)} MB`;

(async () => {
  let releases;
  try {
    const res = await fetch("https://api.github.com/repos/gugupy/Anjarai.App/releases?per_page=20", {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!res.ok) return;
    releases = await res.json();
  } catch {
    return;
  }
  // Newest first; only published releases that have the disk image.
  const withDmg = releases
    .filter((r) => !r.draft)
    .map((r) => ({ release: r, asset: r.assets?.find((a) => a.name === ASSET) }))
    .filter((r) => r.asset);
  const stable = withDmg.find((r) => !r.release.prerelease);
  const beta = withDmg.find((r) => r.release.prerelease);
  const version = (r) => r.release.tag_name.replace(/^v/, "");

  if (stable) {
    $("dl-meta").textContent = `Version ${version(stable)} · ${sizeOf(stable.asset)} · ${REQS}`;
  } else if (beta) {
    // No stable release yet: the beta is the only download, so it's the main button.
    $("dl-mac").href = beta.asset.browser_download_url;
    $("dl-mac").lastChild.textContent = " Download beta for macOS";
    $("dl-meta").textContent = `Beta ${version(beta)} · ${sizeOf(beta.asset)} · ${REQS}`;
    $("dl-notes").href = beta.release.html_url;
    return;
  }

  // Offer the beta only if it is newer than the stable release.
  if (beta && (!stable || new Date(beta.release.published_at) > new Date(stable.release.published_at))) {
    $("dl-beta-version").textContent = version(beta);
    $("dl-beta-btn").href = beta.asset.browser_download_url;
    $("dl-beta-btn").textContent = `Download beta · ${sizeOf(beta.asset)}`;
    $("dl-beta-notes").href = beta.release.html_url;
    $("dl-beta").hidden = false;
  }
})();
