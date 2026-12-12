# BANYUX Rust Browser (Beta) - Architecture & Product Design

**Project Name:** BANYUX Rust Browser (Beta)  
**Executable:** `banyux-rust-browser`  
**Application ID:** `org.banyux.RustBrowser`  
**Repository:** `git@github.com:muktiaji13/banyux-rust-browser.git`  
**Local Workspace Target:** `/home/mukti/Projects/SO/banyux-rust-browser`  
**Primary Stack:** Rust (Edition 2021), GTK4 (`gtk4 = "0.11"`), WebKitGTK 6.0 (`webkit6 = "0.6.1"`, system `webkitgtk-6.0 2.54.3`), SQLite (`rusqlite = "0.32"`), TOML (`toml = "0.8"`)  
**License:** GPL-3.0-or-later  

---

## 1. Intent & Why

BANYUX OS already has a full Chromium/CEF-based browser (`BANYUX Browser`), which prioritizes Chrome extension compatibility at the cost of a ~285 MB runtime footprint (`libcef.so`), slower startup, Chromium UI constraints, and ~750+ MB memory usage under normal workloads.

The user wants a separate **BANYUX Rust Browser (Beta)** focused first and foremost on being **the lightest, fastest-opening native Rust desktop browser** for Linux and BANYUX OS (tuned for Intel Celeron N4020, 8 GB RAM, Intel UHD 600), with complete control over its UI in Rust so it looks clean, modern, and Firefox-inspired using the professional BANYUX Blue & Dark Slate design language.

(Note: An experimental Servo-engine build would be a separate future project named *BANYUX Browser Servo Base (Beta)* and is explicitly out of scope here.)

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
1. **Ultra-lightweight footprint & fast startup:** Use the system's shared `webkitgtk-6.0` (`2.54.3`) library instead of bundling Chromium/CEF, default `GSK_RENDERER=cairo` when unset on Intel UHD 600 / Celeron N4020, and keep binary + idle memory footprint lean (measured honestly after build; no invented claims).
2. **Firefox-inspired, clean BANYUX Blue UI:** Full custom Rust/GTK4 top tab strip + compact navigation bar + icon-equipped hamburger menu + clean Dark/Light Slate & Blue styling.
3. **Genuine daily browsing usability:**
   - Smart Omnibox distinguishing URLs/domains/localhost/ports/`banyux://` from search queries (Google default, configurable DuckDuckGo/Bing/Brave/custom template).
   - Multi-tab browsing using a `gtk4::Stack` of live `WebView` instances so switching tabs **never reloads or discards** other tabs unnecessarily.
   - Real website favicons in tabs, loading progress indicator, HTTPS/TLS status icon, tab mute, Ctrl+T / Ctrl+W / Ctrl+Shift+T / Ctrl+Tab / Ctrl+L / Ctrl+R / Ctrl+F / Ctrl+D / Ctrl+H / Ctrl+J / Ctrl+Shift+N / F11 fullscreen.
   - Custom `banyux://` internal pages (`banyux://newtab`, `banyux://history`, `banyux://bookmarks`, `banyux://downloads`, `banyux://settings`, `banyux://about`) with Google search bar & quick links on New Tab.
   - Popups & `target="_blank"` links open cleanly inside BANYUX Rust Browser (new tab) instead of launching an external Chromium/Firefox instance.
   - Persistent SQLite storage for Bookmarks, History (capped/clean layout without overflowing boxes), Download records, and TOML configuration.
   - Multiple isolated user Profiles (`Default`, custom profiles backed by separate `webkit6::NetworkSession` data/cache directories) and isolated Private Browsing (`NetworkSession::new_ephemeral()`).
   - Built-in lightweight ad/tracker blocking via WebKit `UserContentFilterStore` rules (toggleable per-profile/global).
   - Maximized main window on normal interactive launch (`--no-maximize` flag supported for automated geometry tests).
4. **Native Linux packaging & local install:** Dedicated BANYUX Rust Browser (Beta) SVG + PNG app icons (`16..512`), `.desktop` launcher, `--user` `~/.local` installer, and stripped zero-`/home/`-path `.deb` build script.

### Non-Goals (Beta Scope)
- Chrome Web Store / Manifest V3 extension compatibility (handled by CEF `BANYUX Browser`).
- Proprietary DRM (Widevine) or custom engine development from scratch.
- Cloud account sync or telemetry.

### Anti-Goals
- Do not bundle Electron, Chromium, CEF, or Node.js.
- Do not disable WebKit's process sandbox.
- Do not silently drop/reload inactive tabs on tab switch.
- Do not leave dead/non-functional menu buttons or placeholder actions.
- Zero em-dashes (`\u{2014}`) in source code, UI strings, and documentation.

---

## 3. Approaches Considered

### Approach A (Selected): Rust + GTK4 + WebKitGTK 6.0 (`webkit6 = "0.6.1"`)
- **How it works:** Pure Rust application embedding `webkit6::WebView` widgets inside a custom `gtk4::ApplicationWindow` (tab bar, compact address bar, iconized menu popover, Find-in-Page bar, Downloads popover, History/Bookmarks/Profile management).
- **Trade-offs:**
  - *Pros:* Shared OS `webkitgtk-6.0` (already installed at `2.54.3`), fast launch, ~200-350 MB typical footprint, full Rust control over UI/tabs/menus/favicons/shortcuts, built-in WebKit multi-process model + sandbox, `NetworkSession` for true profile/ephemeral isolation, `UserContentFilterStore` for zero-extension ad/tracker blocking, fast Google/YouTube compatibility.
  - *Cons:* No Chrome/WebExtensions runtime; depends on host `webkitgtk-6.0` / `gstreamer` codecs.

### Approach B (Rejected for Beta): Servo (`libservo`)
- **Trade-offs:** 100% Rust engine, but requires hours of compilation and 20-30+ GB on Celeron N4020, lacks mature web app/YouTube/WebRTC compatibility, and would be named *BANYUX Browser Servo Base (Beta)*.

### Approach C (Rejected): `wry` / Tauri WebView wrapper
- **Trade-offs:** Designed as an embedded single-page app shell; hides or lacks direct Rust access to multi-tab `WebView` lifecycle, `NetworkSession` profile isolation, `UserContentFilterStore`, TLS certificate errors, `FindController`, and native GTK4 toolbar/menu composition.

---

## 4. Technical Architecture & Components

### Workspace Structure (`/home/mukti/Projects/SO/banyux-rust-browser`)
- `Cargo.toml` - Workspace manifest (`resolver = "2"`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`).
- `crates/rustbrowser-core/` - Engine-independent domain logic & persistence:
  - `config.rs`: XDG paths (`~/.config/banyux-rust-browser/config.toml`), settings (`default_search_engine`, `theme`, `adblock_enabled`, `https_first`, `restore_session`, `home_url`), validation & atomic `0600` writes.
  - `omnibox.rs`: URL vs search query classifier (handles schemes, IPv4/IPv6, `localhost:port`, domain TLDs like `youtube.com`, `banyux://`, dangerous URI rejection like invalid `mailto:` CLI flags or `javascript:` URL bar execution), search URL builder (`google`, `duckduckgo`, `bing`, `brave`, custom `{query}` template).
  - `storage.rs`: SQLite store (`bookmarks`, `history` with bounded titles/URLs, `downloads`, `profiles`, `session_tabs`) with `WAL` mode, URL length clamping, and per-profile DB separation.
  - `adblock.rs`: Built-in WebKit Content Blocker JSON rule generator (blocking common tracker/ad domains cleanly without runtime overhead).
  - `download_safety.rs`: Destination validation, `O_NOFOLLOW` symlink checks, safe filename sanitization, collision renaming (`file (1).ext`), executable warning prompt flag.
  - `pages.rs`: Static/CSP-locked offline HTML/CSS generator for `banyux://newtab`, `banyux://history`, `banyux://bookmarks`, `banyux://downloads`, `banyux://settings`, `banyux://about` (strict BANYUX Blue palette, no overflowing URL boxes, interactive bridge via `webkit6` `UserScript` / `UserContentManager` message handler or URL navigation action).
- `crates/rustbrowser-ui/` - GTK4 + `webkit6` Browser Shell:
  - `theme.rs`: BANYUX Professional Blue & Graphite Slate GTK4 CSS (`popover` styled cleanly without thick black outer borders, Firefox-style rounded active tabs, subtle borderless pill omnibox, crisp scrollbar).
  - `icons.rs`: Embedded custom BANYUX Rust Browser SVG/PNG logo & monochrome symbolic UI icons (ensure every hamburger menu row has an icon + label).
  - `tab.rs`: `BrowserTab` holding a live `webkit6::WebView`, `FindController`, favicon `Texture` cache, loading fraction, TLS state, muted state, title, and URI inside a `gtk4::Stack` page (switching tabs never reloads!).
  - `window.rs`: `BrowserWindow` with:
    - Top Tab Strip (tabs with favicon + title + close button, `+` new tab button, window controls / Private badge).
    - Compact Navigation Toolbar (`Back`, `Forward`, `Reload/Stop`, `Home`, Omnibox with TLS lock + bookmark star, `Profile switcher`, `Downloads badge`, `Shield/Adblock toggle`, `Hamburger Menu` with icons on every item).
    - Collapsible `Find in Page` bar (`Ctrl+F`).
    - Popover menus for Hamburger Menu, Profile Manager (switch/create profile, open Private window), Bookmarks quick list, and Downloads progress/history.
    - Signal handling on `WebView`: `decide-policy` (HTTPS-First upgrade / external scheme confirmation / blocking unsafe schemes), `create` (popups/`target="_blank"` -> open in new tab in same window), `load-changed`, `notify::uri`, `notify::title`, `notify::favicon`, `notify::estimated-load-progress`, `download-started` (`NetworkSession` download signal -> safe download handler), `permission-request` (prompt user per origin for camera/mic/geolocation/notifications).
- `apps/banyux-rust-browser/` - Binary entrypoint (`main.rs`):
  - Non-root guard (`geteuid() == 0` exits cleanly with error).
  - CLI options: `--help`, `--version`, `--doctor`, `--status-json`, `--private`, `--profile <NAME>`, `--no-maximize`, `--quit-after-ms <MS>`, `[URL]...`.
  - Sets `GSK_RENDERER=cairo` if unset before GTK init.
  - Registers `banyux` custom URI scheme on WebKit `WebContext` / `NetworkSession`.
  - Single-instance `gtk4::Application` (`HANDLES_COMMAND_LINE` unless `BANYUX_RUST_BROWSER_NON_UNIQUE=1` or `--quit-after-ms`) so opening a link or second invocation opens a new tab in the active BANYUX Rust Browser window!

---

## 5. Architectural Calls Settled (Ready to Override if Needed)

To keep Beta planning unambiguous and aligned with existing BANYUX conventions:

1. **Multi-Profile & Private Window Ownership (`BrowserWindow` owns `ProfileSession`):**
   - Each `BrowserWindow` owns its `webkit6::NetworkSession`, SQLite DB handle (`profiles/<name>/browser.db`), `UserContentFilterStore`, and session-restore state. Multiple named profiles and Private windows can remain open concurrently inside the single `org.banyux.RustBrowser` `gtk4::Application`.
   - `HANDLES_COMMAND_LINE` routing: `--private` targets an existing Private window or opens a new one; `--profile <name>` targets/opens that profile's window; bare URLs from desktop launchers target the most recent **non-private** window (never leaking external links into Private browsing!).
   - Settings (`theme`, `default_search_engine`, `adblock_enabled`, `https_first`, `restore_session`) live globally in `~/.config/banyux-rust-browser/config.toml`.
   - `banyux://` internal actions bind through a per-`BrowserTab` `UserContentManager` script message handler gated on `webview.uri().starts_with("banyux://")`, ensuring every internal page talks strictly to its own window's profile session.

2. **HTTPS-First & TLS Failure Policy:**
   - Exempt `localhost`, `*.localhost`, `127.0.0.1`, `::1`, `*.local`, and RFC1918 private LAN subnets (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`) from HTTPS-First automatic upgrades so local routers and dev servers work smoothly.
   - Public `http://` navigations attempt `https://` first; if that upgraded attempt fails, `BrowserTab` tracks a per-tab/host temporary exemption and shows an explicit warning interstitial with `"Continue to HTTP Site"` (preventing silent downgrade and infinite loops).
   - Invalid/self-signed TLS certificates (`load-failed-with-tls-errors`) block by default and offer an explicit session-only per-host exception button.

3. **`--status-json` Behavior:**
   - Implemented as a stateless pre-GTK JSON diagnostic dump (matching `banyux-files` / `banyux-app-hub` / `banyux-browser` conventions), reporting `app_id`, `version`, `non_root_uid`, `webkit_version`, `sandbox_enabled`, `config_file`, `profiles_dir`, `search_engine`, `adblock_enabled`, and `https_first` before exiting `0`.

4. **Desktop MIME Registration (Non-Intrusive Beta Policy):**
   - Ships `org.banyux.RustBrowser.desktop` with standard browser metadata without running `xdg-settings` or `update-alternatives`, so installing this Beta browser never hijacks the user's current default browser (`BANYUX Browser` CEF or Firefox).

---

## 6. Security & Sandbox Design

1. **WebKit Multi-Process & Sandbox Isolation:** Do not disable WebKit sandbox (`WebContext::set_sandbox_enabled(true)` / default sandbox enabled; document any bubblewrap/unprivileged userns requirements in `--doctor`).
2. **Profile & Private Session Isolation:**
   - Each named profile uses a dedicated `webkit6::NetworkSession::new(Some(&data_dir), Some(&cache_dir))` + separate SQLite DB (`profiles/<name>/browser.db`).
   - Private windows use `webkit6::NetworkSession::new_ephemeral()` (no disk cookies/cache/localStorage, zero history writes to disk).
3. **Internal `banyux://` Isolation & XSS Safety:**
   - Custom `banyux://` scheme responses strictly escape all dynamic titles/URLs via HTML entity escaping, enforce `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self' data:` (or zero inline scripts if handled via link actions / safe message handler checking origin `banyux://`).
   - Actions from `banyux://` (e.g., search submit, clear history, toggle adblock, change profile, open URL) validate URI origin (`webkit6::WebView::uri().starts_with("banyux://")`) so remote websites can NEVER invoke browser settings/history mutations.
4. **Download & Protocol Hygiene:**
   - Reject path traversal, symlink download targets, and dangerous `mailto:` / `tel:` option-injection (`-` prefix). Prompt confirmation before opening executables.

---

## 7. Verification & Builder Scope

- **Left to Builder:**
  - Confirm exact `webkit6 = "0.6.1"` API signatures against `gtk4 = "0.11"` / `webkitgtk-6.0 2.54.3` during workspace setup.
  - Design a crisp original SVG icon (`org.banyux.RustBrowser.svg`) + PNG set (`16..512`), distinct from CEF `org.banyux.Browser` (Beta badge / sleek BANYUX speed wave/compass-globe motif).
  - Write unit tests for `rustbrowser-core` (omnibox, SQLite bookmarks/history/downloads, adblock JSON, download safety, HTML escaping, private-mode zero persistence).
  - Write GTK4 + WebKitGTK integration tests under `xvfb-run` verifying window launch, multi-tab switch without reload, `banyux://newtab` search submission, popup/new-tab opening, private window isolation, hamburger menu icons, and clean shutdown.
  - Measure real startup time, RSS/PSS memory (New Tab, 1 tab, 5 tabs) on this host (`Celeron N4020`) and document honestly in `README.md` / `docs/PERFORMANCE.md`.
  - Install to `/home/mukti/.local` via `scripts/install.sh --user`, verify `.desktop` launcher & icon, and push to `git@github.com:muktiaji13/banyux-rust-browser.git`.
