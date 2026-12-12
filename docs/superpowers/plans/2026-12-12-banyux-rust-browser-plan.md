# BANYUX Rust Browser (Beta) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build `BANYUX Rust Browser (Beta)` (`banyux-rust-browser`, `org.banyux.RustBrowser`), an ultra-lightweight native Linux Rust + GTK4 + WebKitGTK 6.0 browser in `/home/mukti/Projects/SO/banyux-rust-browser`, install it locally under `/home/mukti/.local`, measure real Celeron N4020 startup/memory usage, and push to `git@github.com:muktiaji13/banyux-rust-browser.git`.

**Architecture:** Workspace with three crates: `rustbrowser-core` (pure Rust config, omnibox/URL validation, HTTPS-First policy helper, SQLite profile storage, WebKit Content Blocker rules, download safety, and offline CSP-locked `banyux://` HTML pages), `rustbrowser-ui` (GTK4 + `webkit6` browser shell where each `BrowserWindow` owns its `ProfileSession` with isolated `NetworkSession` and live `WebView` tabs inside a `gtk4::Stack`), and `banyux-rust-browser` (non-root CLI/GUI entrypoint, custom URI scheme registration, `HANDLES_COMMAND_LINE` routing).

**Tech Stack:** Rust 2021, `gtk4 = "0.11"`, `gdk4 = "0.11"`, `gio = "0.22"`, `glib = "0.22"`, `webkit6 = "0.6.1"` (features `["v2_50"]`, linking system `webkitgtk-6.0 2.54.3`), `rusqlite = { version = "0.32", features = ["bundled"] }`, `serde`, `serde_json`, `toml`.

**Spec:** `/home/mukti/.gemini/antigravity/brain/28526a9d-40ef-4a12-9d21-2cc4811a3ba7/banyux-rust-browser-design.md`

## Global Constraints

- Application ID: `org.banyux.RustBrowser`, Executable: `banyux-rust-browser`, Title: `BANYUX Rust Browser (Beta)`, License: `GPL-3.0-or-later`.
- Refuse execution as `root` (`geteuid() == 0` exits non-zero).
- Keep WebKit multi-process sandbox enabled (never disable sandbox flags or pass `--no-sandbox`).
- Zero em-dashes (`\u{2014}`) in code, UI labels, comments, docs, and commits.
- Zero `cargo clippy --workspace --all-targets -- -D warnings` warnings; `CARGO_BUILD_JOBS=2` on Celeron N4020.
- Default `GSK_RENDERER=cairo` when unset before GTK initialization; launch interactive GUI maximized (`--no-maximize` flag supported).
- Inactive tabs remain live in `gtk4::Stack` so switching tabs never reloads or discards pages silently.
- Packaged release binary must contain zero developer `/home/` paths (`--remap-path-prefix` + `strip`).

## Review Focus

1. **HTTPS-First upgrade/fallback loop:** Public `http://example.com` upgrades once to `https://example.com`; if TLS/network fails, `HttpsUpgradeTracker` marks `(tab_id, host)` as explicitly exempted after user clicks `"Continue to HTTP Site"` so navigating back or reloading does not loop infinitely, while `localhost`, `127.0.0.1`, `::1`, `*.local`, and RFC1918 LAN IPs stay exempt from upgrade. (Test pinned in Task 2 + Task 7.)
2. **Omnibox & external URI injection:** Inputs starting with `javascript:`, `data:`, `vbscript:`, or dangerous `mailto:-flag` CLI-injection payloads are rejected cleanly rather than navigated or passed to external launchers; search queries with dots/spaces (e.g. `"rust 1.80 release"`) route to Google Search rather than failing DNS lookup. (Test pinned in Task 2.)
3. **Private window & multi-profile link isolation:** Opening an external URL via secondary CLI invocation (`HANDLES_COMMAND_LINE`) while only a Private window is open opens a new non-private Default window instead of routing into Private browsing, and `--private` never writes history/session rows to disk SQLite. (Test pinned in Task 3 + Task 7.)
4. **Symlink & traversal download attacks:** A server `Content-Disposition` filename like `../../.bashrc` or saving into a symlinked downloads directory is sanitized/rejected via `O_NOFOLLOW` checks, and duplicate filenames auto-increment cleanly (`report (1).pdf`) without overwriting. (Test pinned in Task 4.)
5. **Untrusted page calling `banyux://` JS bridge:** Only tabs whose `webkit6::WebView::uri()` starts with `banyux://` are permitted to trigger `banyux://` actions (clear history, toggle adblock, change search engine, switch profile); remote `https://` pages calling the script message channel are dropped. (Test pinned in Task 4 + Task 7.)

---

## File Structure

- `Cargo.toml`, `.gitignore`, `LICENSE`, `README.md`
- `docs/PERFORMANCE.md` (actual measured startup, idle/1-tab/5-tab RSS & PSS on Celeron N4020)
- `crates/rustbrowser-core/Cargo.toml`, `src/lib.rs`
  - `src/config.rs`: XDG paths, `BrowserConfig`, `SearchEngineKind`, TOML load/save (`0600` atomic)
  - `src/omnibox.rs`: URL/search classifier, HTTPS-First local-host checker, `HttpsUpgradeTracker`, unsafe URI filter
  - `src/storage.rs`: SQLite `ProfileStore` (WAL, bookmarks, bounded history, downloads, session tabs, profile registry)
  - `src/adblock.rs`: WebKit Content Blocker JSON rule set generator
  - `src/download_safety.rs`: Safe filename sanitizer, `O_NOFOLLOW` target directory validation, collision-free path resolver, executable extension detector
  - `src/pages.rs`: Offline CSP-locked HTML/CSS templates for `banyux://newtab`, `banyux://bookmarks`, `banyux://history`, `banyux://downloads`, `banyux://settings`, `banyux://about`, plus `http-warning` / `tls-warning` error pages
  - `tests/core_comprehensive_tests.rs`: Comprehensive core unit & security regression tests
- `crates/rustbrowser-ui/Cargo.toml`, `src/lib.rs`
  - `src/theme.rs`: BANYUX Blue & Dark/Light Slate GTK4 stylesheet (`popover`, tabs, omnibox pill, find bar, scrollbars)
  - `src/icons.rs`: Brand SVG loader + symbolic helper icons
  - `src/tab.rs`: `BrowserTab` wrapping `webkit6::WebView`, `FindController`, favicon/TLS/progress/mute signals, popup forwarding, HTTPS-First / TLS warning handling
  - `src/profile_session.rs`: `ProfileSession` owning `webkit6::NetworkSession` (persistent or ephemeral), `UserContentFilterStore`, `ProfileStore`, and active downloads
  - `src/popovers.rs`: Iconized Hamburger Menu popover, Bookmarks popover, Downloads popover, Profile Switcher popover
  - `src/window.rs`: `BrowserWindow` (`ApplicationWindow`, tab strip, nav toolbar, omnibox, find bar, `gtk4::Stack`, shortcuts, session save/restore)
  - `tests/gtk_ui_lifecycle_tests.rs`: Live Xvfb GTK4 + WebKitGTK UI lifecycle tests
- `apps/banyux-rust-browser/Cargo.toml`, `src/main.rs`
- `resources/icons/hicolor/.../org.banyux.RustBrowser.{svg,png}`, `resources/desktop/org.banyux.RustBrowser.desktop`
- `scripts/install.sh`, `scripts/uninstall.sh`, `scripts/build-deb.sh`

---

### Task 1: Workspace Initialization & `rustbrowser-core` Config + Storage Foundation

**Files:**
- Create: `/home/mukti/Projects/SO/banyux-rust-browser/Cargo.toml`, `.gitignore`, `LICENSE`
- Create: `crates/rustbrowser-core/Cargo.toml`, `src/lib.rs`, `src/config.rs`, `src/storage.rs`
- Test: `crates/rustbrowser-core/tests/core_comprehensive_tests.rs`

**Interfaces:**
- Produces:
  - `AppPaths::resolve_default() -> Self`, `AppPaths::from_test_root(root: &Path) -> Self`, `AppPaths::profile_dir(&self, profile: &str) -> PathBuf`
  - `BrowserConfig` (fields: `theme: ThemePreference`, `default_search_engine: SearchEngineKind`, `custom_search_template: Option<String>`, `adblock_enabled: bool`, `https_first: bool`, `restore_session: bool`, `active_profile: String`, `download_dir: Option<PathBuf>`)
  - `BrowserConfig::load_or_default(path: &Path) -> Self`, `BrowserConfig::save_atomic(&self, path: &Path) -> Result<(), String>`
  - `ProfileStore::open(db_path: &Path) -> Result<Self, String>`
  - `ProfileStore::{add_bookmark, remove_bookmark, list_bookmarks, is_bookmarked, record_visit, list_history, clear_history, record_download, update_download_state, list_downloads, save_session_tabs, load_session_tabs}`
  - `sanitize_profile_name(raw: &str) -> Option<String>`

- [ ] **Step 1: Initialize repo, workspace skeleton, and failing unit tests for Config & SQLite Storage**
  Write tests `config_atomic_roundtrip_and_corrupt_recovery` and `storage_bookmarks_history_downloads_and_session_isolation` in `crates/rustbrowser-core/tests/core_comprehensive_tests.rs` asserting `0600` config persistence, corrupt TOML fallback, bounded URL/title lengths, bookmark CRUD, history ordering, download logging, and profile name validation rejecting `../evil`.

- [ ] **Step 2: Run `cargo test` to verify RED**
  Run: `cd /home/mukti/Projects/SO/banyux-rust-browser && cargo test -p rustbrowser-core`
  Expected: FAIL with missing types/functions.

- [ ] **Step 3: Implement `config.rs` and `storage.rs`**
  Implement `AppPaths`, `BrowserConfig`, `SearchEngineKind`, `ThemePreference`, and `ProfileStore` (SQLite WAL mode, safe `sanitize_profile_name` `[a-zA-Z0-9_-]`, atomic temp-file + `0600` chmod + rename writes). Verify `SearchEngineKind` defaults to `Google`.

- [ ] **Step 4: Run `cargo test -p rustbrowser-core` to verify GREEN**
  Run: `cd /home/mukti/Projects/SO/banyux-rust-browser && CARGO_BUILD_JOBS=2 cargo test -p rustbrowser-core`
  Expected: PASS (2/2 tests).

- [ ] **Step 5: Commit Task 1**
  Commit workspace skeleton, `config.rs`, `storage.rs`, and passing tests.

---

### Task 2: Omnibox Classifier, URI Safety Filter, & HTTPS-First State Tracker

**Files:**
- Create: `crates/rustbrowser-core/src/omnibox.rs`
- Modify: `crates/rustbrowser-core/src/lib.rs`, `crates/rustbrowser-core/tests/core_comprehensive_tests.rs`

**Interfaces:**
- Consumes: `SearchEngineKind` from Task 1.
- Produces:
  - `OmniboxResolution::{Navigate(String), Internal(String), Blocked { reason: String }}`
  - `resolve_omnibox_input(raw: &str, engine: SearchEngineKind, custom_template: Option<&str>, https_first: bool) -> OmniboxResolution`
  - `is_local_or_private_host(host: &str) -> bool`
  - `is_safe_external_uri(uri: &str) -> Result<(), String>`
  - `HttpsUpgradeTracker` (`mark_upgraded`, `is_pending_upgrade`, `grant_http_fallback`, `is_http_exempt`, `clear_tab`)

- [ ] **Step 1: Write failing tests covering omnibox URL vs search, HTTPS-First local exemptions, fallback loop guard, and unsafe URI rejection**
  Add `omnibox_classifies_urls_searches_local_exemptions_and_blocks_unsafe_schemes` and `https_upgrade_tracker_prevents_upgrade_fallback_loops` to `core_comprehensive_tests.rs`. Assert:
  - `"youtube.com"` with `https_first=true` -> `Navigate("https://youtube.com/")`
  - `"http://127.0.0.1:8080/api"` / `"localhost:3000"` / `"http://router.local"` -> stays `http://`
  - `"rust 1.80 release"` -> Google search URL `https://www.google.com/search?q=rust+1.80+release`
  - `"banyux://history"` -> `Internal("banyux://history/")`
  - `"javascript:alert(1)"`, `"mailto:-f/etc/passwd"` -> `Blocked`
  - `HttpsUpgradeTracker` prevents re-upgrading `(tab_id, host)` once `grant_http_fallback` is called.

- [ ] **Step 2: Run test to verify RED**
  Run: `cargo test -p rustbrowser-core omnibox`
  Expected: FAIL (`omnibox` module not found).

- [ ] **Step 3: Implement `crates/rustbrowser-core/src/omnibox.rs`**
  Implement `resolve_omnibox_input`, `is_local_or_private_host`, `is_safe_external_uri`, and `HttpsUpgradeTracker`.

- [ ] **Step 4: Run tests to verify GREEN**
  Run: `CARGO_BUILD_JOBS=2 cargo test -p rustbrowser-core`
  Expected: PASS.

- [ ] **Step 5: Commit Task 2**

---

### Task 3: Ad/Tracker Content Blocker, Download Safety, & Offline `banyux://` Pages

**Files:**
- Create: `crates/rustbrowser-core/src/adblock.rs`, `crates/rustbrowser-core/src/download_safety.rs`, `crates/rustbrowser-core/src/pages.rs`
- Modify: `crates/rustbrowser-core/src/lib.rs`, `crates/rustbrowser-core/tests/core_comprehensive_tests.rs`

**Interfaces:**
- Consumes: `BrowserConfig`, `SearchEngineKind`, `BookmarkEntry`, `HistoryEntry`, `DownloadEntry` from Task 1.
- Produces:
  - `content_blocker_rules_json() -> &'static str`
  - `resolve_safe_download_path(dir: &Path, suggested_name: &str) -> Result<(PathBuf, bool), String>` (returns `(unique_dest_path, is_executable)`)
  - `render_internal_page(uri: &str, snapshot: &InternalPageData) -> (String, &'static str)`
  - `render_warning_page(kind: WarningPageKind, target_uri: &str, detail: &str) -> String` (for HTTP-only confirmation & self-signed TLS session bypass)
  - `escape_html(input: &str) -> String`

- [ ] **Step 1: Write failing tests for adblock JSON validity, symlink/traversal download safety, XSS-safe page rendering, and warning pages**
  Add `adblock_rules_are_valid_webkit_content_blocker_json`, `download_safety_blocks_symlinks_traversal_and_flags_executables`, and `internal_pages_escape_html_and_lock_csp` to `core_comprehensive_tests.rs`.

- [ ] **Step 2: Run test to verify RED**
  Expected: FAIL.

- [ ] **Step 3: Implement `adblock.rs`, `download_safety.rs`, and `pages.rs`**
  - `adblock.rs`: Valid WebKit `ContentExtension` JSON rules blocking common telemetry/ad networks (and CSS cosmetic rules).
  - `download_safety.rs`: `symlink_metadata` / `O_NOFOLLOW` directory safety checks, `basename`-only sanitization, ` (N)` collision suffixing, executable check (`.sh`, `.AppImage`, `.deb`, `.run`, `.bin`, `.exe`, `.py`).
  - `pages.rs`: Clean BANYUX Blue HTML/CSS UI for `banyux://newtab` (Google search box + quick links + bookmarks + recent sites), `banyux://bookmarks`, `banyux://history` (CSS `overflow-wrap: anywhere` / clamped row layout so long URLs never overflow card borders), `banyux://downloads`, `banyux://settings`, `banyux://about`, plus interactive `http-warning` and `tls-warning` interstitial templates posting messages strictly via `window.webkit.messageHandlers.banyuxBridge.postMessage(...)`.

- [ ] **Step 4: Run tests to verify GREEN**
  Run: `CARGO_BUILD_JOBS=2 cargo test -p rustbrowser-core`
  Expected: PASS.

- [ ] **Step 5: Commit Task 3**

---

### Task 4: Theme, Icons, & `ProfileSession` (WebKit `NetworkSession` + Content Filter Store)

**Files:**
- Create: `crates/rustbrowser-ui/Cargo.toml`, `src/lib.rs`, `src/theme.rs`, `src/icons.rs`, `src/profile_session.rs`
- Create: `resources/icons/hicolor/.../org.banyux.RustBrowser.{svg,png}`

**Interfaces:**
- Consumes: `rustbrowser-core` APIs from Tasks 1-3.
- Produces:
  - `apply_browser_theme(pref: ThemePreference)`
  - `banyux_brand_svg() -> &'static str`
  - `ProfileSession::open_persistent(paths: &AppPaths, profile: &str, cfg: &BrowserConfig) -> Result<Self, String>`
  - `ProfileSession::open_private(paths: &AppPaths, cfg: &BrowserConfig) -> Result<Self, String>`
  - `ProfileSession::{profile_name, is_private, network_session, user_content_manager, store, set_adblock_enabled}`

- [ ] **Step 1: Verify `webkit6 = "0.6.1"` API signatures with a minimal build check and scaffold `rustbrowser-ui`**
  Create `crates/rustbrowser-ui/Cargo.toml`, `theme.rs` (BANYUX Blue & Dark/Light Slate CSS with Firefox-inspired active tab rounding, borderless omnibox capsule, zero black popover shadow border), `icons.rs`, and original BANYUX Rust Browser (Beta) SVG + PNG icons (`16..512`, distinct from CEF `org.banyux.Browser`).

- [ ] **Step 2: Write unit/integration tests for `ProfileSession` ephemeral vs persistent isolation**
  In `crates/rustbrowser-ui/tests/gtk_ui_lifecycle_tests.rs`, write `profile_session_isolates_private_from_persistent_storage`.

- [ ] **Step 3: Implement `profile_session.rs`**
  Bind `webkit6::NetworkSession::new_ephemeral()` for private mode and `webkit6::NetworkSession::new(Some(...), Some(...))` for named profiles; wire `UserContentFilterStore` asynchronously to load `content_blocker_rules_json()` when `adblock_enabled` is true; bind `network_session.connect_download_started` cleanly to a download state list (`ActiveDownload`) using `resolve_safe_download_path`.

- [ ] **Step 4: Run `cargo check` and `xvfb-run cargo test` to verify GREEN**
  Expected: PASS cleanly with zero clippy warnings.

- [ ] **Step 5: Commit Task 4**

---

### Task 5: Live `BrowserTab` (`WebView`, Favicons, Popups, HTTPS-First, TLS & `banyux://` Bridge)

**Files:**
- Create: `crates/rustbrowser-ui/src/tab.rs`
- Modify: `crates/rustbrowser-ui/src/lib.rs`

**Interfaces:**
- Consumes: `ProfileSession`, `HttpsUpgradeTracker`, `resolve_omnibox_input`, `render_internal_page`, `render_warning_page`.
- Produces:
  - `TabCallbacks` (closures for `on_meta_changed`, `on_open_new_tab`, `on_internal_action`, `on_permission_prompt`)
  - `BrowserTab::new(tab_id: u64, session: &ProfileSession, initial_uri: &str, callbacks: TabCallbacks) -> Rc<Self>`
  - `BrowserTab::{widget, webview, load_uri, go_back, go_forward, reload_or_stop, can_go_back, can_go_forward, is_loading, progress, title, uri, is_https, is_muted, toggle_mute, favicon_paintable, find_next, find_prev, clear_find, open_devtools}`

- [ ] **Step 1: Implement `BrowserTab` cleanly wrapping `webkit6::WebView` and `UserContentManager`**
  - Register `banyuxBridge` script message handler gated strictly on `webview.uri().is_some_and(|u| u.starts_with("banyux://") || u.starts_with("about:"))`!
  - Wire `decide-policy`: external schemes validated via `is_safe_external_uri` (prompt or launch safely); HTTPS-First upgrade on navigation policy with `HttpsUpgradeTracker` loop guard.
  - Wire `create` signal: open `target="_blank"` / JS popups inside `on_open_new_tab` (never launching external Chrome/Firefox).
  - Wire `load-failed` & `load-failed-with-tls-errors`: show `http-warning` (for failed HTTPS upgrade) or `tls-warning` (for invalid certs) with session-only host exception tracking.
  - Wire `notify::favicon`, `notify::title`, `notify::uri`, `notify::estimated-load-progress`, `notify::is-loading`, and `permission-request`.

- [ ] **Step 2: Add `BrowserTab` test in `gtk_ui_lifecycle_tests.rs` verifying `banyux://newtab` load, favicon/title updates, and rejecting `https://` untrusted message injection**

- [ ] **Step 3: Run `xvfb-run` tests to verify GREEN**
  Expected: PASS.

- [ ] **Step 4: Commit Task 5**

---

### Task 6: Firefox-Inspired `BrowserWindow`, Iconized Popovers, & Keyboard Shortcuts

**Files:**
- Create: `crates/rustbrowser-ui/src/popovers.rs`, `crates/rustbrowser-ui/src/window.rs`
- Modify: `crates/rustbrowser-ui/src/lib.rs`, `crates/rustbrowser-ui/tests/gtk_ui_lifecycle_tests.rs`

**Interfaces:**
- Consumes: `BrowserTab`, `ProfileSession`, `BrowserConfig`, `apply_browser_theme`.
- Produces:
  - `WindowLaunchOptions { initial_urls: Vec<String>, profile_name: Option<String>, is_private: bool, maximize: bool }`
  - `BrowserWindow::build(app: &gtk4::Application, paths: AppPaths, opts: WindowLaunchOptions, on_spawn_window: ...) -> Rc<Self>`
  - `BrowserWindow::{gtk_window, open_tab_uri, profile_name, is_private, tab_count, switch_tab, close_tab_index}`

- [ ] **Step 1: Implement `popovers.rs` (Hamburger Menu with icons on EVERY row, Bookmarks popover, Downloads popover with Open/Open Folder/Cancel + executable confirmation, Profile Switcher popover)**

- [ ] **Step 2: Implement `window.rs` with Firefox-inspired BANYUX Blue UI & non-discarding `gtk4::Stack` tabs**
  - Top Tab Strip: scrollable tabs showing website favicon (or BANYUX globe fallback), title, close `×`, `+` New Tab, Private badge if ephemeral.
  - Compact Nav Bar: Back, Forward, Reload/Stop, Home, Omnibox with TLS lock + Bookmark Star, Shield/Adblock toggle, Downloads button, Profile button, Hamburger Menu (`≡` with iconized items).
  - Keyboard shortcuts: `Ctrl+T`, `Ctrl+W`, `Ctrl+Shift+T`, `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Ctrl+L`, `Ctrl+R`/`F5`, `Ctrl+F`, `Ctrl+D`, `Ctrl+H`, `Ctrl+J`, `Ctrl+Shift+N`, `F11`, `F12` (DevTools).
  - Verify switching tabs only calls `tab_stack.set_visible_child_name(...)` (zero reload!).

- [ ] **Step 3: Expand `gtk_ui_lifecycle_tests.rs` to exercise tab open/switch without reload, search/URL omnibox, hamburger menu icons, bookmarks/history, and clean shutdown**

- [ ] **Step 4: Run `cargo clippy --workspace --all-targets -- -D warnings` and `xvfb-run` tests**
  Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit Task 6**

---

### Task 7: Application Binary Entrypoint (`main.rs`), URI Scheme Handler, & CLI Routing

**Files:**
- Create: `apps/banyux-rust-browser/Cargo.toml`, `apps/banyux-rust-browser/src/main.rs`

**Interfaces:**
- Consumes: `BrowserWindow`, `WindowLaunchOptions`, `AppPaths`, `BrowserConfig`, `render_internal_page`.
- Produces: Executable `banyux-rust-browser` (`--help`, `--version`, `--doctor`, `--status-json`, `--private`, `--profile <NAME>`, `--no-maximize`, `--quit-after-ms <MS>`, `[URL]...`).

- [ ] **Step 1: Implement `apps/banyux-rust-browser/src/main.rs`**
  - Non-root check (`libc::geteuid() == 0`).
  - Set `GSK_RENDERER=cairo` if unset before GTK init.
  - Register `banyux` URI scheme on WebKit `WebContext::default()` cleanly so `banyux://newtab`, `banyux://history`, `banyux://bookmarks`, `banyux://downloads`, `banyux://settings`, `banyux://about` serve directly with strict CSP.
  - `HANDLES_COMMAND_LINE` routing: `--private` targets/opens Private window; `--profile <name>` targets/opens that profile window; bare URLs route to most recent non-private window (never Private!).

- [ ] **Step 2: Write CLI tests (`--help`, `--version`, `--status-json`, root-refusal unit test) & test Xvfb launch (`--quit-after-ms`)**

- [ ] **Step 3: Run `cargo clippy --workspace --all-targets -- -D warnings` and `xvfb-run` workspace tests**
  Expected: PASS.

- [ ] **Step 4: Commit Task 7**

---

### Task 8: Packaging, Desktop Launcher, Local Install (`~/.local`), Benchmarks & GitHub Push

**Files:**
- Create: `resources/desktop/org.banyux.RustBrowser.desktop`, `scripts/install.sh`, `scripts/uninstall.sh`, `scripts/build-deb.sh`, `README.md`, `docs/PERFORMANCE.md`

- [ ] **Step 1: Create `.desktop`, `install.sh` (rewriting `Exec=`/`TryExec=` for `--user`/`--prefix` without `xdg-settings` default hijack), `uninstall.sh`, and `build-deb.sh` (with `--remap-path-prefix` + `strip`)**

- [ ] **Step 2: Write packaging/hygiene test verifying zero em-dashes, valid `.desktop`, all hicolor icons, and zero `/home/` strings in stripped release binary**

- [ ] **Step 3: Build release binary (`cargo build --release`), build `.deb` (`scripts/build-deb.sh`), install to `/home/mukti/.local` (`bash scripts/install.sh --user`), verify `update-desktop-database` & `gtk-update-icon-cache`**

- [ ] **Step 4: Measure real startup time and RSS/PSS memory (New Tab, 1 tab, 5 tabs) under `xvfb-run` on this host and record exact measured figures in `docs/PERFORMANCE.md` and `README.md` (with prominent `## System Requirements` section)**

- [ ] **Step 5: Visually inspect screenshot of `banyux-rust-browser` (`banyux://newtab`, iconized hamburger menu, Firefox-inspired BANYUX Blue chrome)**

- [ ] **Step 6: Run final `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `git remote add origin git@github.com:muktiaji13/banyux-rust-browser.git`, and push `main`!**
