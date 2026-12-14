// Anjarai — anjarai.app. Small, dependency-free interactions.

document.documentElement.classList.remove("no-js");
document.documentElement.classList.add("js");

const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)").matches;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Run fn once, the first time el scrolls into view.
function onceInView(el, fn, threshold = 0.35) {
  if (!("IntersectionObserver" in window)) { fn(); return; }
  const io = new IntersectionObserver((entries) => {
    if (entries.some((e) => e.isIntersecting)) { io.disconnect(); fn(); }
  }, { threshold });
  io.observe(el);
}

// ---------- grid lines draw in as each section arrives ----------
document.querySelectorAll(".band").forEach((band) => {
  if (band.classList.contains("hero")) { band.classList.add("seen"); return; }
  onceInView(band, () => band.classList.add("seen"), 0.05);
});

// ---------- accordions: one item open at a time ----------
// Each accordion can drive a visual on the right via onOpen(key).
function accordion(root, onOpen) {
  const items = [...root.querySelectorAll(".acc-item")];
  const open = (key) => {
    for (const item of items) {
      item.querySelector(".acc-btn").setAttribute("aria-expanded", String(item.dataset.key === key));
    }
    onOpen?.(key);
  };
  items.forEach((item, i) => {
    const btn = item.querySelector(".acc-btn");
    const panel = item.querySelector(".acc-panel");
    const inner = document.createElement("div");
    inner.className = "acc-inner";
    inner.append(...panel.childNodes);
    panel.append(inner);
    panel.id = `${root.dataset.accordion}-${item.dataset.key}`;
    btn.setAttribute("aria-controls", panel.id);
    btn.addEventListener("click", () => open(item.dataset.key));
    btn.addEventListener("keydown", (e) => {
      const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
      if (!step) return;
      e.preventDefault();
      items[(i + step + items.length) % items.length].querySelector(".acc-btn").focus();
    });
  });
  return open;
}


// ---------- features: accordion <-> panels ----------
const panels = document.querySelectorAll("[data-panel]");
const detectPanel = document.querySelector('[data-panel="detect"]');
accordion(document.querySelector('[data-accordion="features"]'), (key) => {
  panels.forEach((p) => {
    const show = p.dataset.panel === key;
    if (show && p.hidden) {
      p.hidden = false;
      p.classList.remove("panel-in");
      void p.offsetWidth;
      p.classList.add("panel-in");
    } else if (!show) {
      p.hidden = true;
    }
  });
  if (key === "detect") playDetect();
});

// Emulator detection: scan, then find each emulator in turn.
let detectRun = 0;
async function playDetect() {
  if (reducedMotion) return;
  const run = ++detectRun;
  const title = detectPanel.querySelector(".detect-title");
  const rows = [...detectPanel.querySelectorAll(".detect li")];
  title.classList.add("scanning");
  title.textContent = "Scanning 127.0.0.1 for emulators";
  rows.forEach((r) => r.classList.add("pending"));
  await sleep(900);
  for (const r of rows) {
    if (run !== detectRun) return;
    r.classList.remove("pending");
    await sleep(380);
  }
  if (run !== detectRun) return;
  title.classList.remove("scanning");
  title.textContent = "Local emulators detected";
}
onceInView(detectPanel, () => { if (!detectPanel.hidden) playDetect(); }, 0.6);

// ---------- "B" jumps to the build section, as the button hints ----------
document.addEventListener("keydown", (e) => {
  if (e.key.toLowerCase() !== "b" || e.metaKey || e.ctrlKey || e.altKey) return;
  if (e.target.closest("input, textarea, [contenteditable], .app")) return;
  document.getElementById("get").scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
});

// ---------- hero: a faithful mock of the app's browser view ----------
// Mirrors src/ui/workspace.rs and src/ui/browser.rs, which use the native macOS
// look: a translucent sidebar with the traffic lights, Home and Connections; a
// unified toolbar (back, folder title, actions); a striped list with Finder-style
// icons; a details pane; Finder's path bar; a centred status bar.
const KB = 1024, MB = KB * 1024, GB = MB * 1024;
const dir = (name, children) => ({ name, children });
// `ago` is seconds before page load, so "5 min ago" stays true whenever you visit.
const loadedAt = Math.floor(Date.now() / 1000);
const file = (name, size, ago, type, etag) => ({ name, size, modified: loadedAt - ago, type, etag });
const tag = () => `"${[...crypto.getRandomValues(new Uint8Array(16))].map((b) => b.toString(16).padStart(2, "0")).join("")}"`;

const CONNECTIONS = [
  {
    name: "prod-assets", sub: "s3://prod-assets · AWS eu-west-1",
    tree: [
      dir("invoices", [
        file("2025-11-acme.pdf", 182 * KB, 89333, "application/pdf", tag()),
        file("2025-10-acme.pdf", 176 * KB, 3443229, "application/pdf", tag()),
        file("2025-10-globex.pdf", 204 * KB, 3377550, "application/pdf", tag()),
      ]),
      dir("images", [
        file("hero@2x.webp", 1.4 * MB, 342556, "image/webp", tag()),
        file("logo.svg", 6 * KB, 1362288, "image/svg+xml", tag()),
      ]),
      dir("releases", [
        file("app-1.4.2.dmg", 84 * MB, 143998, "application/x-apple-diskimage", tag()),
      ]),
      file("robots.txt", 112, 10456200, "text/plain", tag()),
      file("sitemap.xml", 18 * KB, 203387, "application/xml", tag()),
    ],
  },
  {
    name: "ml-datasets", sub: "gs://ml-datasets",
    tree: [
      dir("raw", [
        dir("2025-11", [
          file("events-000.parquet", 1.12 * GB, 94640, "application/octet-stream", tag()),
          file("events-001.parquet", 1.07 * GB, 94557, "application/octet-stream", tag()),
        ]),
        dir("2025-10", [file("events-000.parquet", 980 * MB, 3638081, "application/octet-stream", tag())]),
      ]),
      dir("models", [file("ranker-v7.onnx", 340 * MB, 477710, "application/octet-stream", tag())]),
      file("README.md", 4 * KB, 477567, "text/markdown", tag()),
    ],
  },
  {
    name: "Azurite (local)", sub: "devstoreaccount1/demo",
    tree: [
      dir("docs", [file("plan.md", 2 * KB, 5269, "text/markdown", tag()), dir("notes", [file("todo.txt", 312, 5269, "text/plain", tag())])]),
      dir("images", [file("sample.bin", 64 * KB, 5268, "application/octet-stream", tag())]),
      file("config.json", 418, 5270, "application/json", tag()),
      file("readme.txt", 96, 5270, "text/plain", tag()),
    ],
  },
  {
    name: "Home folder", sub: "/Users/you", local: true,
    tree: [
      dir("Desktop", [file("notes.txt", 2 * KB, 6600)]),
      dir("Documents", [file("taxes-2025.pdf", 2.3 * MB, 1955835)]),
      dir("Screenshots", [file("Screenshot 2025-12-12 at 09.41.png", 1.8 * MB, 89318)]),
      file(".zshrc", 3 * KB, 6215400),
    ],
  },
];

const state = { conn: 0, path: [], selected: -1, status: null, filter: "" };
const $ = (id) => document.getElementById(id);

// format_size() from src/ui/mod.rs
function formatSize(n) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = n, u = 0;
  while (v >= 1024 && u < units.length - 1) { v /= 1024; u++; }
  return u === 0 ? `${Math.round(n)} B` : `${v.toFixed(1)} ${units[u]}`;
}

// time_ago() and format_modified() from src/ui/mod.rs
function timeAgo(secs) {
  if (secs < 60) return "just now";
  if (secs < 3600) return `${Math.floor(secs / 60)} min ago`;
  if (secs < 86400) return `${Math.floor(secs / 3600)} h ago`;
  if (secs < 172800) return "yesterday";
  return `${Math.floor(secs / 86400)} days ago`;
}
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
function formatModified(t) {
  const now = Math.floor(Date.now() / 1000);
  if (now - t < 7 * 86400) return timeAgo(Math.max(0, now - t));
  const d = new Date(t * 1000);
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
}
// format_date_time() in src/ui/mod.rs: "13 Dec 2026 at 02:26 UTC"
const formatDateTime = (t) => {
  const d = new Date(t * 1000), p = (n) => String(n).padStart(2, "0");
  const mon = d.toLocaleString("en-GB", { month: "short", timeZone: "UTC" });
  return `${d.getUTCDate()} ${mon} ${d.getUTCFullYear()} at ${p(d.getUTCHours())}:${p(d.getUTCMinutes())} UTC`;
};

// kind_label() from src/ui/mod.rs
const KINDS = [
  ["PDF", "pdf"], ["Image", "png jpg jpeg gif webp avif heic bmp tiff svg ico"], ["Video", "mp4 mov mkv webm avi"],
  ["Audio", "mp3 wav flac aac ogg m4a"], ["Text", "txt log"], ["Markdown", "md markdown"], ["CSV", "csv tsv"],
  ["JSON", "json jsonl ndjson"], ["XML", "xml"], ["YAML", "yaml yml"], ["TOML", "toml"], ["HTML", "html htm"],
  ["Parquet", "parquet"], ["Avro", "avro"], ["ORC", "orc"], ["Archive", "zip gz tgz tar bz2 xz zst 7z rar"],
  ["Disk image", "dmg iso img"], ["Source code", "rs py js ts tsx jsx go java c h cpp rb swift kt sh sql"],
  ["Document", "doc docx odt rtf"], ["Spreadsheet", "xls xlsx ods"], ["Presentation", "ppt pptx odp"],
];
function kindLabel(name, isDir) {
  if (isDir) return "Folder";
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return "File";
  const ext = name.slice(dot + 1).toLowerCase();
  const hit = KINDS.find(([, exts]) => exts.split(" ").includes(ext));
  return hit ? hit[0] : `${ext.toUpperCase()} file`;
}

// Everything in the open folder: folders first, then by name, as in the app.
function allEntries() {
  let entries = CONNECTIONS[state.conn].tree;
  for (const name of state.path) entries = entries.find((e) => e.name === name).children;
  return [...entries].sort((a, b) => (!!b.children - !!a.children) || a.name.localeCompare(b.name));
}
// The rows shown: filter_items() from src/ui/browser.rs, a case-insensitive
// substring match on the name, surrounding spaces ignored.
function currentEntries() {
  const q = state.filter.trim().toLowerCase();
  return q ? allEntries().filter((e) => e.name.toLowerCase().includes(q)) : allEntries();
}

function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v);
  }
  node.append(...children);
  return node;
}

// Small stand-ins for the icons the app takes from macOS (Finder's folder and
// document icons, the Computer and Network images).
const svg = (body, w = 16, h = 16) => {
  const t = document.createElement("template");
  t.innerHTML = `<svg width="${w}" height="${h}" viewBox="0 0 16 16" aria-hidden="true">${body}</svg>`;
  return t.content.firstChild;
};
const ICONS = {
  folder: '<path d="M1 4.2c0-.7.5-1.2 1.2-1.2h3.6l1.4 1.4h6.6c.7 0 1.2.5 1.2 1.2v7.2c0 .7-.5 1.2-1.2 1.2H2.2c-.7 0-1.2-.5-1.2-1.2z" fill="#4aa4e8"/><path d="M1 6.2c0-.6.5-1 1-1h12c.6 0 1 .4 1 1v6.6c0 .7-.5 1.2-1.2 1.2H2.2c-.7 0-1.2-.5-1.2-1.2z" fill="#6cbcf5"/>',
  doc: '<path d="M3.5 1h6l3 3v10.2c0 .4-.4.8-.8.8H3.5c-.4 0-.8-.4-.8-.8V1.8c0-.4.4-.8.8-.8z" fill="#fafafa" stroke="#b9b9b9" stroke-width=".8"/><path d="M9.5 1v3h3" fill="#e4e4e4" stroke="#b9b9b9" stroke-width=".8" stroke-linejoin="round"/>',
  computer: '<rect x="2.5" y="3" width="11" height="7.5" rx="1" fill="#5a8fd8" stroke="#3b3b3d" stroke-width="1"/><path d="M1 12h14l-.8 1.3H1.8z" fill="#a8a8ad"/>',
  network: '<circle cx="8" cy="8" r="6.5" fill="#58a6e8"/><path d="M1.5 8h13M8 1.5c-2.4 2.6-2.4 10.4 0 13M8 1.5c2.4 2.6 2.4 10.4 0 13M3 4.5h10M3 11.5h10" fill="none" stroke="#e9f4ff" stroke-width=".8"/>',
};
const icon = (name) => svg(ICONS[name]);

function renderConnections() {
  $("conns").replaceChildren(...CONNECTIONS.map((c, i) =>
    el("li", {
      role: "option", tabindex: "0", "aria-selected": String(i === state.conn),
      onclick: () => openConnection(i),
      onkeydown: (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); openConnection(i); } },
    }, icon(c.local ? "computer" : "network"), el("span", { class: "conn-name" }, c.name))));
}

function renderToolbar() {
  const e = currentEntries()[state.selected];
  $("tb-up").disabled = state.path.length === 0;
  $("tb-download").disabled = !e || !!e.children;
  $("tb-delete").disabled = !e;
  // Title: the folder, or the connection at its root; subtitle one level up.
  const c = CONNECTIONS[state.conn];
  $("tb-title").textContent = state.path.at(-1) ?? c.name;
  $("tb-sub").textContent = state.path.length ? c.name : c.sub;
}

function renderCrumbs() {
  // Finder's path bar: the connection, then each folder, each with its icon.
  const crumbs = [[CONNECTIONS[state.conn].name, []], ...state.path.map((seg, i) => [seg, state.path.slice(0, i + 1)])];
  const last = crumbs.length - 1;
  $("crumbs").replaceChildren(...crumbs.flatMap(([label, path], i) => [
    ...(i > 0 ? [el("span", { class: "sep", "aria-hidden": "true" }, "›")] : []),
    el("button", { type: "button", class: i === last ? "current" : "", onclick: () => go(path) }, svg(ICONS.folder, 14, 14), label),
  ]));
}

function renderFiles() {
  const entries = currentEntries();
  $("colhead").hidden = entries.length === 0;
  $("files").replaceChildren(...(entries.length
    ? entries.map((e, i) =>
      el("div", {
        class: "app-row", role: "option", "aria-selected": String(i === state.selected),
        onclick: (ev) => (ev.detail >= 2 ? open(i) : select(i)),
      },
      el("span", { class: "ico" }, icon(e.children ? "folder" : "doc")),
      el("span", { class: "fname" }, e.name),
      el("span", { class: "meta size" }, e.children ? "" : formatSize(e.size)),
      el("span", { class: "meta kind" }, kindLabel(e.name, !!e.children)),
      el("span", { class: "meta modified" }, e.modified ? formatModified(e.modified) : "")))
    : [el("p", { class: "app-empty" }, allEntries().length ? `No items match “${state.filter.trim()}”` : "This folder is empty")]));
  renderToolbar();
  renderDetails();
  renderStatus();
}

function renderDetails() {
  const e = currentEntries()[state.selected];
  if (!e) {
    $("details").replaceChildren(el("p", { class: "empty" }, "Select an item to see details"));
    return;
  }
  const path = "/" + [...state.path, e.name].join("/") + (e.children ? "/" : "");
  const rows = [["Name", e.name], ["Path", path], ["Type", e.children ? "Folder" : "File"]];
  if (!e.children) {
    rows.push(["Size", formatSize(e.size)]);
    if (e.modified) rows.push(["Modified", formatDateTime(e.modified)]);
    if (e.type) rows.push(["Content type", e.type]);
    if (e.etag) rows.push(["ETag", e.etag]);
  }
  $("details").replaceChildren(...rows.map(([k, v]) => el("div", { class: "kv" }, el("span", {}, k), el("span", {}, v))));
}

// folder_summary() from src/ui/browser.rs: "6 items · 7.6 MB in 5 files"
function folderSummary(entries) {
  const count = (n, one, many) => `${n} ${n === 1 ? one : many}`;
  const text = count(entries.length, "item", "items");
  const files = entries.filter((e) => !e.children);
  if (!files.length) return text;
  const total = files.reduce((sum, f) => sum + f.size, 0);
  return `${text} · ${formatSize(total)} in ${count(files.length, "file", "files")}`;
}

function renderStatus() {
  const s = $("status");
  s.classList.toggle("is-info", !!state.status);
  const n = allEntries().length;
  s.textContent = state.status
    ?? (state.filter.trim() ? `Showing ${currentEntries().length} of ${n} ${n === 1 ? "item" : "items"}` : folderSummary(currentEntries()));
}
function setStatus(text) { state.status = text; renderStatus(); }

function render() { renderConnections(); renderCrumbs(); renderFiles(); }
// A filter belongs to the folder it was typed in, so moving clears it.
function clearFilter() { state.filter = ""; $("tb-filter").value = ""; }
function openConnection(i) { state.conn = i; state.path = []; state.selected = -1; state.status = null; clearFilter(); render(); }
function go(path) { state.path = path; state.selected = -1; state.status = null; clearFilter(); renderCrumbs(); renderFiles(); }
function setFilter(text) { state.filter = text; state.selected = -1; state.status = null; renderFiles(); }
function select(i) {
  state.selected = i;
  document.querySelectorAll(".app-row").forEach((r, j) => r.setAttribute("aria-selected", String(j === i)));
  renderToolbar();
  renderDetails();
}
function open(i) {
  const e = currentEntries()[i];
  if (e.children) go([...state.path, e.name]);
  else setStatus(`In the app, this asks where to save ${e.name}.`);
}

// toolbar, as far as a web page can go
$("tb-up").addEventListener("click", () => go(state.path.slice(0, -1)));
$("tb-refresh").addEventListener("click", () => { state.status = null; renderFiles(); });
$("tb-upload").addEventListener("click", () => setStatus("In the app, this opens a file picker."));
$("tb-download").addEventListener("click", () => open(state.selected));
$("tb-mkdir").addEventListener("click", () => setStatus("In the app, this asks for a folder name."));
$("tb-delete").addEventListener("click", () => setStatus("In the app, this asks before deleting."));

// the filter field: live as you type; arrows move the selection, Enter goes
// to the list (on the first match), Esc clears
const filterInput = $("tb-filter");
filterInput.addEventListener("input", () => setFilter(filterInput.value));
filterInput.addEventListener("keydown", (e) => {
  const n = currentEntries().length;
  if (e.key === "Escape") { e.preventDefault(); clearFilter(); setFilter(""); $("files").focus(); }
  else if (e.key === "Enter") { e.preventDefault(); if (state.selected < 0 && n) select(0); $("files").focus(); }
  else if (e.key === "ArrowDown") { e.preventDefault(); if (n) select(Math.min(n - 1, state.selected + 1)); }
  else if (e.key === "ArrowUp") { e.preventDefault(); if (n) select(Math.max(0, state.selected - 1)); }
});

// keyboard, as in the app: arrows select, Enter opens, Backspace or ⌘↑ goes up
const list = $("files");
list.tabIndex = 0;
list.addEventListener("keydown", (e) => {
  const n = currentEntries().length;
  if (e.key === "ArrowDown" && !e.metaKey) { e.preventDefault(); select(Math.min(n - 1, state.selected + 1)); }
  else if (e.key === "ArrowUp" && !e.metaKey) { e.preventDefault(); select(Math.max(0, state.selected - 1)); }
  else if (e.key === "Enter" && state.selected >= 0) { e.preventDefault(); open(state.selected); }
  else if ((e.key === "Backspace" || (e.metaKey && e.key === "ArrowUp")) && state.path.length) {
    e.preventDefault(); go(state.path.slice(0, -1));
  }
});

// ---------- site theme: System / Light / Dark, saved in the browser ----------
const root = document.documentElement;
const systemDark = matchMedia("(prefers-color-scheme: dark)");
function applySiteTheme(mode) {
  root.dataset.mode = mode;
  root.dataset.theme = mode === "system" ? (systemDark.matches ? "dark" : "light") : mode;
  try { localStorage.setItem("anjarai-theme", mode); } catch {}
  document.querySelectorAll("[data-site-theme]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.siteTheme === mode)));
  app.dataset.theme = root.dataset.theme; // the app follows macOS; the mock follows the site
}
document.querySelectorAll("[data-site-theme]").forEach((btn) => btn.addEventListener("click", () => applySiteTheme(btn.dataset.siteTheme)));
systemDark.addEventListener?.("change", () => { if (root.dataset.mode === "system") applySiteTheme("system"); });

const app = $("app");
// Like AppKit, the selected row turns accent-coloured only while the list has
// focus; the self-playing demo counts as focus too.
const setKey = () => app.classList.toggle("is-key", !demo.stopped || document.activeElement === $("files"));
$("files").addEventListener("focus", setKey);
$("files").addEventListener("blur", setKey);
applySiteTheme(root.dataset.mode || "system");

render();

// ---------- features: emulator detection ----------
document.querySelectorAll(".detect-add").forEach((btn) => {
  btn.setAttribute("aria-pressed", "false");
  btn.addEventListener("click", () => {
    const added = btn.getAttribute("aria-pressed") !== "true";
    btn.setAttribute("aria-pressed", String(added));
    btn.textContent = added ? "Added" : "Add";
  });
});

// ---------- get: copy commands ----------
document.querySelectorAll("[data-copy]").forEach((btn) => {
  btn.addEventListener("click", async () => {
    const target = $(btn.dataset.copy);
    const text = target.dataset.full ?? target.innerText;
    try {
      await navigator.clipboard.writeText(text);
      btn.textContent = "Copied";
    } catch {
      btn.textContent = "Select and copy";
    }
    setTimeout(() => { btn.textContent = "Copy"; }, 1800);
  });
});

// ---------- get: the terminal types itself in ----------
const cmds = $("cmds");
cmds.dataset.full = cmds.innerText;
if (!reducedMotion) {
  const code = cmds.querySelector("code");
  const lines = code.innerHTML.split("\n");
  cmds.style.minHeight = `${cmds.offsetHeight}px`; // no layout shift while typing
  code.innerHTML = "";
  onceInView(cmds, async () => {
    const caret = el("span", { class: "caret", "aria-hidden": "true" });
    for (const [i, line] of lines.entries()) {
      if (i) code.append("\n");
      if (!line.trim() || line.includes('class="c"')) {
        // comments and blank lines appear at once
        code.insertAdjacentHTML("beforeend", line);
        await sleep(line.trim() ? 160 : 60);
        continue;
      }
      const span = el("span");
      code.append(span, caret);
      for (const ch of line) { span.textContent += ch; await sleep(22 + Math.random() * 30); }
      await sleep(220);
    }
    code.append(caret);
  }, 0.5);
}

// ---------- hero: the app plays a short demo of itself ----------
// A pointer opens a bucket, walks into folders, downloads a file, uploads one
// to Azurite and goes back to the start. It stops for good as soon as the visitor
// touches the window, and pauses while the window is off screen.
const demo = { stopped: reducedMotion, visible: false };
const cursor = el("div", { class: "cursor", "aria-hidden": "true" });
app.append(cursor);
setKey();

function stopDemo() {
  if (demo.stopped) return;
  demo.stopped = true;
  cursor.classList.add("gone");
  setKey();
}
["pointerdown", "keydown", "wheel", "touchstart"].forEach((type) =>
  app.addEventListener(type, (e) => { if (e.isTrusted) stopDemo(); }, { passive: true }));

if ("IntersectionObserver" in window) {
  new IntersectionObserver((entries) => { demo.visible = entries[0].isIntersecting; }, { threshold: 0.4 }).observe(app);
} else {
  demo.visible = true;
}

class DemoStopped extends Error {}
async function wait(ms) {
  const end = performance.now() + ms;
  while (performance.now() < end || !demo.visible) {
    if (demo.stopped) throw new DemoStopped();
    await sleep(Math.min(100, Math.max(16, end - performance.now())));
  }
  if (demo.stopped) throw new DemoStopped();
}

async function moveTo(target) {
  if (!target) return;
  const a = app.getBoundingClientRect(), t = target.getBoundingClientRect();
  const x = t.left - a.left + Math.min(t.width * 0.35, 60);
  const y = t.top - a.top + t.height * 0.55;
  cursor.style.transform = `translate(${x}px, ${y}px)`;
  await wait(750);
}
async function click(target, { double = false } = {}) {
  await moveTo(target);
  for (let n = 0; n < (double ? 2 : 1); n++) {
    cursor.classList.remove("clicking");
    void cursor.offsetWidth;
    cursor.classList.add("clicking");
    await wait(double ? 140 : 220);
  }
}
const rowNamed = (name) => [...document.querySelectorAll(".app-row")].find((r) => r.querySelector(".fname").textContent === name);
const connNamed = (name) => [...document.querySelectorAll("#conns li")].find((li) => li.textContent.includes(name));
const rowIndex = (name) => currentEntries().findIndex((e) => e.name === name);

// Transfers report bytes so far in the status line, as the app does.
async function transfer(total, label) {
  for (let n = 0; n < total; n += total * (0.05 + Math.random() * 0.08)) {
    setStatus(`${label} ${formatSize(n)}`);
    await wait(90);
  }
}

const uploaded = file("q4-report.pdf", 2.4 * MB, 0, "application/pdf", tag());

async function playDemo() {
  while (true) {
    // reset to the starting state
    const azurite = CONNECTIONS[2].tree;
    if (azurite.includes(uploaded)) azurite.splice(azurite.indexOf(uploaded), 1);
    if (!cursor.classList.contains("shown")) {
      // start in the middle of the window, not over the window controls
      cursor.style.transition = "none";
      cursor.style.transform = `translate(${app.clientWidth * 0.55}px, ${app.clientHeight * 0.55}px)`;
      void cursor.offsetWidth;
      cursor.style.transition = "";
      cursor.classList.add("shown");
    }
    await wait(1400);

    await click(connNamed("ml-datasets"));
    openConnection(1);
    await wait(500);

    await click(rowNamed("raw"), { double: true });
    open(rowIndex("raw"));
    await wait(450);
    await click(rowNamed("2025-11"), { double: true });
    open(rowIndex("2025-11"));
    await wait(450);

    await click(rowNamed("events-000.parquet"));
    select(rowIndex("events-000.parquet"));
    await wait(1100);

    const big = selectedSize();
    await click($("tb-download"));
    await transfer(big, "Downloading events-000.parquet…");
    setStatus(`Downloaded events-000.parquet (${formatSize(big)}) to /Users/you/Downloads/events-000.parquet`);
    await wait(1600);

    await click(connNamed("Azurite"));
    openConnection(2);
    await wait(500);
    await click($("tb-upload"));
    await transfer(uploaded.size, "Uploading q4-report.pdf (1/1)…");
    azurite.push(uploaded);
    renderFiles();
    setStatus("Uploaded 1 file(s)");
    await wait(900);
    await click(rowNamed("q4-report.pdf"));
    select(rowIndex("q4-report.pdf"));
    await wait(1500);

    // filter a folder as you type
    await click(connNamed("prod-assets"));
    openConnection(0);
    await wait(500);
    await click(rowNamed("invoices"), { double: true });
    open(rowIndex("invoices"));
    await wait(500);
    await click(filterInput);
    for (const ch of "acme") {
      filterInput.value += ch;
      setFilter(filterInput.value);
      await wait(180);
    }
    await wait(1800);
    clearFilter();
    setFilter("");
    await wait(600);

    await click(connNamed("prod-assets"));
    openConnection(0);
    await wait(2000);
  }
}
const selectedSize = () => currentEntries()[state.selected]?.size ?? 0;

if (!demo.stopped) {
  playDemo().catch((e) => { if (!(e instanceof DemoStopped)) throw e; });
}
