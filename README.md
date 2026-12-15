<p align="center"><img src="assets/icon/anjarai-256.png" width="128" alt="Anjarai icon"></p>

# Anjarai

**Browse local folders and cloud storage in one place.** · [anjarai.app](https://anjarai.app)

Anjarai is a native desktop file explorer for local and cloud storage, built with
[Apache OpenDAL](https://opendal.apache.org/) (storage access) and
[GPUI](https://www.gpui.rs/) (UI, the framework behind the Zed editor).

One UI works with any storage that OpenDAL supports. These backends are
available today:

| Backend          | OpenDAL scheme | Status |
|------------------|----------------|--------|
| Local filesystem | `fs`           | ✅     |
| Amazon S3 & S3-compatible (R2, MinIO, Wasabi…) | `s3` | ✅ (tested against RustFS) |
| Google Cloud Storage | `gcs`      | ✅ (tested against fake-gcs-server) |
| Azure Blob       | `azblob`       | ✅ (tested against Azurite) |
| Microsoft Azure (sign in) | `azblob` per container | ✅ every storage account your Microsoft account can reach |

Credentials can be left empty to use each cloud's standard sources: `~/.aws`
profiles and `AWS_*` variables for S3, gcloud application-default credentials
for GCS, and Azure environment credentials for Azure Blob.

## Features

- **Home page** (shown on launch): connection cards, recent folders (saved
  between launches), one-click "add" cards for each backend, and a shortcut
  reference.
- **Native macOS look**: a unified toolbar under a transparent title bar, the
  traffic lights in a translucent (vibrancy) sidebar, macOS system colours,
  Finder's own file and folder icons, a striped list whose selection uses your
  accent colour, a Finder-style path bar, and a full menu bar (File, Edit,
  View, Go, Window, Help) with the standard About panel.
- **Light, dark and system themes**, switched from **View › Appearance**.
- Saved connections in a sidebar, created through a form that each backend
  describes, and editable afterwards (pencil on the Home card or sidebar row).
- **Sign in with Microsoft**: one "Microsoft Azure" entry that browses
  *Subscriptions › Storage accounts › Containers › files* across every tenant
  the account belongs to; new storage accounts appear by themselves. See
  *Sign in with Microsoft* below.
- Secret fields (keys and tokens) are stored in the OS keychain and never
  written to the config file.
- Folder browsing with a clickable path bar and a fast scrolling list (`uniform_list`).
- **Filter a folder** by name as you type, from the field at the right of the
  toolbar (`⌘F`). Matching ignores case; the status bar shows how many items
  match, and the filter clears when you open another folder.
- Size, kind and modified time for every file, right in the list. They come from the
  listing itself, so no extra request per file. Kind is worked out from the file extension.
- A details panel showing size, last modified, content type and ETag.
- Upload (several files at once), download, new folder, and delete (folders
  are deleted with everything inside, after a confirmation).
- Uploads and downloads stream in chunks and show progress in the status bar.
- Keyboard navigation.

### Keyboard shortcuts

| Key | Action |
|-----|--------|
| `⌘N` | New connection |
| `⌘⇧N` | New folder |
| `⌘U` | Upload files |
| `⌘D` | Download selected file |
| `⌘⇧H` | Home page |
| `↑` / `↓` | Select previous / next item |
| `Enter` | Open folder, or download file |
| `Backspace` / `⌘↑` | Go up one folder |
| `⌘R` | Refresh |
| `⌘F` | Filter the folder by name (`Enter` goes to the list, `Esc` clears) |
| `⌘⌫` | Delete selected item |
| `⌘W` / `⌘M` | Close / minimize window |
| `⌘H` / `⌘⌥H` | Hide Anjarai / hide others |
| `⌘Q` | Quit |

Every shortcut is also listed in the menu bar.

In text fields, `Enter` submits and `Esc` cancels.

---

## Getting started

### Prerequisites

- Rust with **edition 2024** support (developed with rustc 1.100).
- macOS (primary target). Linux and Windows should build because GPUI and
  keyring support them, but they are untested.
- Optional, for cloud-backend development: Docker (see *Local emulators*),
  plus the Azure CLI and AWS CLI for creating containers/buckets.

### Run

```sh
cargo run            # builds and starts target/debug/anjarai
```

### Package for macOS

```sh
scripts/package-macos.sh     # dist/Anjarai.app and dist/Anjarai-macOS.dmg
ARCHS="aarch64-apple-darwin x86_64-apple-darwin" scripts/package-macos.sh   # universal
```

The script builds a release binary, puts it in `Anjarai.app` with the icon and
`assets/macos/Info.plist` (version from `Cargo.toml`), signs it, and makes a
drag-to-Applications disk image. Without `SIGN_IDENTITY` the app is ad-hoc
signed, and macOS asks users to approve it once in *Privacy & Security*. With a
Developer ID (`SIGN_IDENTITY`, plus `APPLE_ID`, `APPLE_TEAM_ID` and
`APPLE_APP_PASSWORD`) it is signed with the hardened runtime and notarized.

### Package for Linux

```sh
# build dependencies (Debian/Ubuntu)
sudo apt-get install -y pkg-config libfontconfig1-dev libfreetype-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev
scripts/package-linux.sh     # dist/Anjarai-Linux-<arch>.tar.gz
```

The archive holds the binary, a desktop entry (`assets/linux/app.anjarai.desktop`),
the icon and `install.sh`, which installs for the current user into
`~/.local` (`install.sh --uninstall` removes it). At runtime the app needs a
Vulkan driver and a Secret Service keyring (GNOME Keyring or KWallet).

### Release

Push a version tag and `.github/workflows/release.yml` builds macOS (a
universal disk image), Linux (`ubuntu-24.04`, x86_64 tar.gz) and Windows
(x86_64 zip) in parallel, and publishes all three as one GitHub Release once
every build has succeeded:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

**Betas.** Give the version a suffix, in `Cargo.toml` and the tag alike, and it
is published as a GitHub pre-release:

```sh
# Cargo.toml: version = "0.2.0-beta.1"
git tag v0.2.0-beta.1 && git push origin v0.2.0-beta.1
```

Pre-releases never become GitHub's "latest", so the main download button keeps
serving the newest stable version. The download page offers a beta separately
when it is newer than the stable release, or as the main download if there is
no stable release yet. About shows the full version (`0.2.0-beta.1`); the
bundle's version fields get the numeric part (`0.2.0`), as macOS requires. The
workflow stops if the tag and `Cargo.toml` disagree.

The website's download page (`website/download.html`) links to
`releases/latest/download/Anjarai-macOS.dmg`, so it always serves the newest
release. To sign and notarize in CI, add the secrets listed at the top of the
workflow.

The app icon is an *anjarai petti* (spice box) that is also a storage stack: the
open top holds seven spice cups, one for each kind of storage, and the body is
banded like the usual database symbol. It is flat vector art in two colours
(indigo `#2a1f5c`, saffron `#f4a940`), generated from code in `assets/icon/`:

| File | What |
|---|---|
| `anjarai.svg`, `anjarai-*.png`, `Anjarai.icns` | App icon (two colours) |
| `anjarai-mono.svg` | The mark alone in one colour (`currentColor`; black when used via `<img>`), for favicons and template icons |
| `anjarai-detailed.svg` / `-1024.png` | Illustrated variant with spice textures, for marketing |

At runtime the app also shows the icon itself (`src/app_icon.rs`): it sets the
macOS Dock icon so `cargo run` doesn't show a generic one, sets the X11 window
icon on Linux, and shows the logo in the sidebar and on the Home page
(`brand::logo()`, the PNG embedded with `include_bytes!`).

`make_svg.py` draws the flat icons, `make_detailed_svg.py` the illustrated one,
and `build.sh` renders everything (needs Python 3, Google Chrome and macOS
`sips`/`iconutil`).

Click **+ Add**, pick a backend, fill in the fields and click **Save**.

### Test

```sh
cargo test                     # unit tests + local filesystem round trip
cargo clippy --all-targets     # should be warning-free
```

---

## Local emulators

`docker-compose.yml` runs one local emulator per cloud backend. Data lives in
Docker volumes, so it survives restarts. All credentials here are local
development defaults, **not secrets**.

```sh
docker compose up -d           # start all three
docker compose up -d s3        # or just one: azurite | s3 | fake-gcs
docker compose stop            # stop
docker compose down -v         # remove containers and their data
```

| Backend | Emulator | Address |
|---------|----------|---------|
| Azure Blob | [Azurite](https://github.com/Azure/Azurite) | `127.0.0.1:10000` |
| S3 | [RustFS](https://github.com/rustfs/rustfs) (MinIO-compatible) | `127.0.0.1:9000`, web console `:9001` |
| GCS | [fake-gcs-server](https://github.com/fsouza/fake-gcs-server) | `127.0.0.1:4443` |

> The official MinIO images are no longer published on Docker Hub, so RustFS
> is used for S3. Any S3-compatible server works the same way.

### Create buckets / containers

OpenDAL works *inside* a bucket or container, so create them first:

```sh
# Azure Blob (Azure CLI)
export AZURITE_CS='DefaultEndpointsProtocol=http;AccountName=devstoreaccount1;AccountKey=Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==;BlobEndpoint=http://127.0.0.1:10000/devstoreaccount1;'
az storage container create --name demo --connection-string "$AZURITE_CS"

# S3 (AWS CLI, pointed at RustFS; doesn't touch your ~/.aws config)
AWS_ACCESS_KEY_ID=rustfsadmin AWS_SECRET_ACCESS_KEY=rustfsadmin AWS_REGION=us-east-1 \
AWS_CONFIG_FILE=/dev/null AWS_SHARED_CREDENTIALS_FILE=/dev/null \
  aws --endpoint-url http://127.0.0.1:9000 s3 mb s3://demo

# GCS (fake-gcs-server JSON API, no auth)
curl -X POST 'http://127.0.0.1:4443/storage/v1/b?project=local' \
  -H 'Content-Type: application/json' -d '{"name":"demo"}'
```

### Connect from the app

| Backend | Fields |
|---------|--------|
| **Azure Blob** | Storage account `devstoreaccount1` · Container `demo` · Account key: the dev key in `AZURITE_CS` above · Endpoint `http://127.0.0.1:10000/devstoreaccount1` |
| **Amazon S3** | Bucket `demo` · Access key ID `rustfsadmin` · Secret access key `rustfsadmin` · Endpoint `http://127.0.0.1:9000` (Region can stay empty) |
| **Google Cloud Storage** | Bucket `demo` · Endpoint `http://127.0.0.1:4443` (leave Service account empty; request signing is skipped automatically for `localhost`/`127.0.0.1` endpoints) |

### Auto-detection

When the app starts (and whenever you go Home), it probes the default emulator
ports in the background (300 ms timeout, all in parallel). Each one is
recognised by what it *answers*, not just an open port:

| Backend | Port | Recognised by | Pre-filled in the form |
|---------|------|---------------|------------------------|
| Azure Blob | 10000 | `Server: Azurite-Blob/<version>` | account, dev key, endpoint; you type the container |
| S3 | 9000 | S3 error document + `x-amz-request-id` header | endpoint; plus default keys when identified as **RustFS** (`GET /health`) or **MinIO** (`Server: MinIO`) |
| GCS | 4443 | `GET /storage/v1/b` → `storage#buckets` | endpoint and the first bucket; the banner lists all buckets |

Home lists them in a compact "Local emulators detected" card, one row per
emulator, skipping any you already have a connection for. **Add** opens the
pre-filled form. **Not now** hides that row until restart; **Never** is saved
per backend (`hidden_detections = ["azblob", "s3", "gcs"]` in `connections.toml`).
The code is in `src/storage/detect.rs`.

### Emulator integration tests

`azblob_round_trip`, `s3_round_trip` and `gcs_round_trip` in
`src/storage/ops.rs` are marked `#[ignore]` because they need the emulators.
Create an `explorer-test` bucket/container in each (as above), then:

```sh
cargo test -- --ignored
```

Each run writes under a new random prefix and cleans up after itself. The
endpoints default to the compose ports; override them with `AZURITE_ENDPOINT`,
`S3_ENDPOINT` or `GCS_ENDPOINT`.

---

## Website

The anjarai.app site lives in `website/`: plain HTML, CSS and JavaScript with no
build step. Open `website/index.html` in a browser to preview it, and deploy the
folder to any static host. `assets/icon/build.sh` copies the icons into
`website/assets/`.

## Architecture

```
src/
├── main.rs              Starts the app: Tokio runtime, key bindings, main window
├── app_icon.rs          Dock icon (macOS) and window icon (X11) at runtime
├── brand.rs             App name, website, app id, config folder name, logo
├── runtime.rs           Bridge between GPUI and Tokio (TokioRt global, spawn_io)
├── system.rs            macOS bits: accent colour, Finder file icons, About panel
├── storage/             No UI code; tested on its own
│   ├── mod.rs           Connection model, open(), build_operator()
│   ├── kind.rs          BackendKind: scheme, label, form fields, defaults
│   ├── source.rs        What the browser browses: one operator, or an Azure account
│   ├── ops.rs           Async operations: list, stat, upload, download, delete, create_dir
│   ├── azure/           Sign in with Microsoft (auth.rs), Resource Manager (arm.rs),
│   │                    the subscription › account › container tree (session.rs)
│   ├── config.rs        Load/save connections.toml (secret fields stripped)
│   ├── secrets.rs       OS keychain get/set/delete
│   └── detect.rs        Local emulator detection (Azurite, S3, fake-gcs)
└── ui/
    ├── mod.rs           Shared widgets (buttons, toolbar buttons, drag region), formatting
    ├── theme.rs         macOS-style light/dark palette, system accent
    ├── menus.rs         Menu bar and app-wide actions (About, Hide, Quit…)
    ├── workspace.rs     Root view: sidebar, home page or browser, modal form
    ├── home.rs          Home page (rendered by Workspace from its own data)
    ├── backend_picker.rs  Searchable backend dropdown used by the form
    ├── browser.rs       Toolbar, file list, details, path bar, status bar
    ├── connection_form.rs  Form built from BackendKind::fields()
    └── text_input.rs    Single-line input (adapted from gpui examples/input.rs)
```

### Sign in with Microsoft

- **Flow:** OAuth authorization code with PKCE and a loopback redirect
  (`storage/azure/auth.rs`). The browser does the sign-in, Microsoft redirects
  to `http://localhost:<random port>`, and the app trades the one-time code for
  tokens. There is no client secret, and the app never sees the password.
- **Personal Microsoft accounts** (Outlook, Hotmail, or another address such
  as Gmail used for an Azure subscription) must enter their **Azure
  directory** in the form, e.g. `yournamegmail.onmicrosoft.com` (Azure portal ›
  Microsoft Entra ID › Overview › Primary domain). Without it, sign-in starts at
  the work-and-school entrance (`organizations`), which sends personal accounts
  back to "Pick an account" in a loop. With it, sign-in goes straight to that
  directory. Work and school accounts can leave it empty.
- **What is stored:** only the refresh token, in the Keychain (field
  `refresh_token`). Microsoft rotates it on use, and the newest is saved each
  time. Access tokens live in memory.
- **Browsing:** the levels above containers come from Azure Resource Manager
  (`storage/azure/arm.rs`) and are read-only. Inside a container, an OpenDAL
  `Azblob` operator signs requests with the user's storage token, through a
  custom `credential_provider` (`storage/azure/session.rs`).
- **Data access needs a data role:** *Storage Blob Data Reader* or
  *Contributor* on the account or container. Owners and Contributors don't
  have it by default. Without it a container shows an explanation and a **Use
  account key instead** button, which fetches the account key with `listKeys`
  and keeps it in memory for the session.
- **App registration:** the client ID is `brand::AZURE_CLIENT_ID`, or
  `ANJARAI_AZURE_CLIENT_ID` for development. To create one in Microsoft Entra
  ID › App registrations › New registration:
  1. Supported account types: *Accounts in any organizational directory and
     personal Microsoft accounts*.
  2. Redirect URI: platform *Public client/native (mobile & desktop)*, URI
     `http://localhost`.
  3. Authentication › *Allow public client flows*: Yes.
  4. API permissions › Add: *Azure Service Management* › `user_impersonation`,
     and *Azure Storage* › `user_impersonation` (delegated).
  5. Copy the *Application (client) ID*. It isn't a secret.

### Async model: GPUI + Tokio

OpenDAL's HTTP-based services need a **Tokio** runtime, but GPUI uses its own
executor. `runtime.rs` keeps one multi-threaded Tokio runtime as a GPUI
`Global`, and `spawn_io(cx, future)` runs storage work on it. Because a Tokio
`JoinHandle` can be awaited from any executor, a GPUI task simply awaits the
result and then updates the view:

```rust
let task = spawn_io(cx, async move { ops::list(&op, &path).await });
cx.spawn(async move |this, cx| {
    let result = task.await;
    this.update(cx, |browser, cx| { /* apply result */ cx.notify(); }).ok();
}).detach();
```

Rules of thumb:
- Never call OpenDAL directly on the UI thread; always go through `spawn_io`.
- Every navigation increments `Browser::generation`. Results that arrive from
  an older generation are dropped, so a slow listing can't overwrite a newer
  folder.
- Progress for long transfers goes through a `futures::channel::mpsc` channel:
  the Tokio side sends byte counts and a GPUI task updates the status bar.

### Paths

All paths are relative to the operator's root, as OpenDAL expects:
- The root folder is `""`.
- Folders end with `/` (`docs/notes/`).
- Files don't (`docs/plan.md`).

`ops::parent()` moves up one level.

### Connections and secrets

- Connections, the theme choice and recent folders are saved to
  `<config dir>/anjarai/connections.toml`:
  - macOS: `~/Library/Application Support/anjarai/connections.toml`
  - Linux: `~/.config/anjarai/connections.toml`
- Fields marked `secret: true` are stored in the OS keychain (service
  `app.anjarai`, account `<connection-uuid>/<field-key>`). `config::save` strips
  them from the file as a safeguard.
- **Upgrading from the pre-rename build (`my-app`)**: on first launch the old
  `<config dir>/my-app/` folder is moved to `anjarai/` (only if `anjarai/`
  doesn't exist yet), and each keychain secret saved under service `my-app` is
  moved to `app.anjarai` the first time it's read.
- `storage::build_operator` merges the saved options with the keychain
  secrets, applies backend defaults (for example, Azure's endpoint is built
  from the account name), and calls `Operator::via_iter(scheme, options)`.

---

## Adding a new backend

You don't need to change the browser or the async code.

1. **Turn on the OpenDAL feature** in `Cargo.toml`:
   ```toml
   opendal = { version = "0.60.0", features = ["services-fs", "services-s3", "services-gcs", "services-azblob", "services-<new>"] }
   ```
2. **Describe the backend** in `src/storage/kind.rs`:
   - Add a variant to `BackendKind` and to `BackendKind::ALL`.
   - Return its OpenDAL scheme from `scheme()` and a display name from `label()`.
   - List its options in `fields()`, using the exact OpenDAL config key names.
     Build them with `Field::text(key, label, placeholder)` plus `.required()`,
     `.secret()` (masked input, value stored in the keychain) or
     `.browse(Browse::File | Browse::Directory)` (adds a native picker).
   - Give it an `icon()`, `description()` and search `keywords()` for the
     backend picker and home page.
   - If an option can be derived from others, fill it in `apply_defaults()`.
3. **Toolbar subtitle**: add a case to `Connection::subtitle()` in
   `src/storage/mod.rs`.
4. **Tests**: add an `apply_defaults` / operator-build test in `kind.rs`. If
   an emulator exists, add it to `docker-compose.yml` and add an `#[ignore]`
   test in `ops.rs` that calls `emulator_op(...)` and the shared `exercise()`
   round trip.

To find each service's option names, see the `*Config` struct in its crate,
e.g. `opendal-service-s3`'s `config.rs`.

---

## Known limitations / roadmap

- Sign in with Microsoft needs `brand::AZURE_CLIENT_ID` set to an app
  registration (see *Sign in with Microsoft*); until then the button explains
  what's missing.
- Azure sign-in with a service principal (`client_id`, `client_secret`,
  `tenant_id`) isn't in the form yet; OpenDAL already supports it.
- Uploads are file-only; folder upload and drag-and-drop are not implemented.
- No copy/move between connections yet (OpenDAL makes this a stream from one
  operator's reader to another's writer).
- The UI has only been tried on macOS.

Planned next (also listed on the website under "Room for more"):

- Drag and drop upload, including whole folders.
- Rename and move in place; quick preview for images and text; sort by any column.
- A transfer list to follow, cancel and retry uploads and downloads.
- Data transforms (ETL): read files from one connection, transform them on the
  way (convert formats such as CSV, JSON and Parquet; filter rows; rename;
  reshape), and write the result to a destination connector: another
  connection, a database or a data warehouse.
- Saved pipelines (source → steps → destination) that can run again later, on
  a schedule, or headless from the command line.
- Share links that expire (presigned URLs for S3, GCS and Azure).
- More OpenDAL services, such as SFTP, WebDAV, Dropbox, OneDrive and Google Drive.
- A signed macOS download, and tested Linux and Windows builds.

## Troubleshooting

- **`hover style already set` panic**: GPUI allows only one `.hover()` per
  element, and `button()` already sets one. Use `primary_button()` or create
  a new helper instead of chaining another `.hover()`.
- **`docker` not found / cannot connect**: check `docker context ls`. If the
  active context points at a runtime that's no longer installed (e.g.
  OrbStack), run `docker context use desktop-linux`.
- **Azure `endpoint is empty`**: fill in the storage account name, or set the
  endpoint explicitly.
- **S3 `PermanentRedirect` / 301**: the bucket lives in another AWS region; set
  **Region** to the bucket's region.
- **GCS `invalid_grant` / credential errors**: run
  `gcloud auth application-default login`, or pick a service-account JSON file
  with **Browse…**.
