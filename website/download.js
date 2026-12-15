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

// ---------- platforms ----------
// The main button offers the visitor's platform; the others are linked below
// it. Links point at releases/latest/download/<file>, which GitHub resolves to
// the newest stable release (pre-releases are never "latest").
const REPO = "https://github.com/gugupy/Anjarai.App";
const PLATFORMS = {
  mac: { label: "macOS", asset: "Anjarai-macOS.dmg", reqs: "macOS 11 or later · Apple silicon and Intel" },
  windows: { label: "Windows", asset: "Anjarai-Windows-x86_64.zip", reqs: "Windows 10 or 11 · 64-bit" },
  linux: { label: "Linux", asset: "Anjarai-Linux-x86_64.tar.gz", reqs: "x86_64 · glibc 2.39+ (Ubuntu 24.04, Debian 13, Fedora 40) · Vulkan" },
};
const $ = (id) => document.getElementById(id);
const sizeOf = (asset) => `${(asset.size / 1024 / 1024).toFixed(0)} MB`;

function detectPlatform() {
  const p = (navigator.userAgentData?.platform || navigator.platform || navigator.userAgent).toLowerCase();
  if (p.includes("win")) return "windows";
  if (p.includes("linux") || p.includes("x11")) return "linux";
  return "mac";
}
// ?platform=windows (or linux, mac) shows that platform's download.
const chosen = new URLSearchParams(location.search).get("platform");
const current = PLATFORMS[chosen] ? chosen : detectPlatform();
const platform = PLATFORMS[current];

function setMain(href, label, meta) {
  $("dl-main").href = href;
  $("dl-main-label").textContent = label;
  $("dl-meta").textContent = meta;
}
setMain(`${REPO}/releases/latest/download/${platform.asset}`, `Download for ${platform.label}`, platform.reqs);
// "Also for": the other two platforms.
$("dl-others").replaceChildren(
  ...Object.entries(PLATFORMS)
    .filter(([key]) => key !== current)
    .flatMap(([key, p], i) => {
      const a = document.createElement("a");
      a.href = `?platform=${key}`;
      a.textContent = p.label;
      return i ? [document.createTextNode(" · "), a] : [a];
    }),
);
document.querySelectorAll("[data-platform]").forEach((el) => {
  el.classList.toggle("is-current", el.dataset.platform === current);
});
// Windows and Linux visitors see their install notes first, above the macOS steps.
if (current !== "mac") {
  $("install").before($("other-platforms"));
}

// ---------- releases: version + size, and a beta if there's a newer one ----------
// Betas are GitHub pre-releases, so they are found through the API. Without
// the API (offline, rate-limited) the page keeps its static links.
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
  // Newest first; only published releases with this platform's file.
  const withAsset = releases
    .filter((r) => !r.draft)
    .map((r) => ({ release: r, asset: r.assets?.find((a) => a.name === platform.asset) }))
    .filter((r) => r.asset);
  const stable = withAsset.find((r) => !r.release.prerelease);
  const beta = withAsset.find((r) => r.release.prerelease);
  const version = (r) => r.release.tag_name.replace(/^v/, "");

  if (stable) {
    $("dl-meta").textContent = `Version ${version(stable)} · ${sizeOf(stable.asset)} · ${platform.reqs}`;
  } else if (beta) {
    // No stable release yet: the beta is the only download, so it's the main button.
    setMain(
      beta.asset.browser_download_url,
      `Download beta for ${platform.label}`,
      `Beta ${version(beta)} · ${sizeOf(beta.asset)} · ${platform.reqs}`,
    );
    $("dl-notes").href = beta.release.html_url;
    return;
  } else {
    // No release has a build for this platform yet.
    $("dl-main").removeAttribute("href");
    $("dl-main").classList.add("is-disabled");
    $("dl-main-label").textContent = `${platform.label} build coming soon`;
    $("dl-meta").textContent = "Build it from source below, or pick another platform.";
    return;
  }

  // Offer the beta only if it is newer than the stable release.
  if (beta && new Date(beta.release.published_at) > new Date(stable.release.published_at)) {
    $("dl-beta-version").textContent = version(beta);
    $("dl-beta-btn").href = beta.asset.browser_download_url;
    $("dl-beta-btn").textContent = `Download beta · ${sizeOf(beta.asset)}`;
    $("dl-beta-notes").href = beta.release.html_url;
    $("dl-beta").hidden = false;
  }
})();
