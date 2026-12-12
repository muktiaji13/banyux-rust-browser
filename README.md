# BANYUX Rust Browser (Beta)

> **Application ID:** `org.banyux.RustBrowser` | **Binary:** `banyux-rust-browser` | **License:** GPL-3.0-or-later

An ultra-lightweight native Linux desktop web browser written in **Rust** using **GTK4** and **WebKitGTK 6.0**, featuring Firefox-inspired **BANYUX Blue** chrome, isolated multi-profile & Private browsing windows, built-in ad/tracker shield, HTTPS-First upgrades with safe local exemptions, and a tiny `3.2 MiB` stripped binary footprint (`~134 MiB` physical PSS on 1 idle tab).

---

## System Requirements

Before installing or running **BANYUX Rust Browser (Beta)**, verify your Linux environment provides these runtime dependencies:

- **Operating System:** BANYUX OS, Ubuntu 24.04+, Debian 13+, Arch Linux, or compatible modern Linux distributions (X11 or Wayland)
- **Runtime Libraries:**
  - `GTK 4` (`>= 4.10`, Ubuntu/Debian package `libgtk-4-1`, Arch `gtk4`)
  - `WebKitGTK 6.0` (`>= 2.40`, Ubuntu/Debian package `libwebkitgtk-6.0-4`, Arch `webkitgtk-6.0`)
  - `SQLite 3` (`libsqlite3-0` / `sqlite`)
  - `bubblewrap` (`bwrap`) and `xdg-dbus-proxy` (required by WebKitGTK process sandboxing)
- **User Account Policy:** Must run as a regular non-root user (`geteuid() != 0` enforced at startup)
- **Hardware Baseline:** Tested on Intel Celeron N4020 (2 cores @ 1.10 GHz, 8 GB RAM)
- **Build-Time Tools (only when compiling from source):** Rust toolchain (`>= 1.80`), `pkg-config`, GTK4 & WebKitGTK 6.0 development headers (`libgtk-4-dev`, `libwebkitgtk-6.0-dev` on Debian/Ubuntu)

---

## Key Features

- **Firefox-Inspired BANYUX Blue Chrome:** Compact tab strip with live website favicons (and BANYUX emblem for internal pages), rounded active tab indicator, borderless omnibox capsule with TLS security icon & bookmark star, and iconized hamburger menu.
- **Zero-Reload Tab Switching:** Live tabs stay mounted inside `gtk4::Stack` so switching tabs preserves DOM/scroll state without reloading pages.
- **Profiles & Private Browsing:** Concurrent isolated persistent profiles (`~/.local/share/banyux-rust-browser/profiles/<name>/`) alongside ephemeral `NetworkSession::new_ephemeral()` Private windows (`--private` / `Ctrl+Shift+N`).
- **HTTPS-First & Session TLS Controls:** Automatically upgrades public HTTP navigations to HTTPS (exempting `localhost`, `127.0.0.1`, `::1`, `*.local`, and RFC1918/CGNAT/ULA LAN addresses) with loop-free fallback warnings and explicit session-only certificate exceptions.
- **Built-In Ad & Tracker Shield:** Native WebKit `UserContentFilterStore` rules blocking common third-party ad/tracker endpoints.
- **Hardened Internal UI (`banyux://`):** Offline New Tab, Bookmarks, History (wrap-safe URL rows), Downloads, Settings, and About pages guarded by strict CSP and URI-gated `banyuxBridge`.
- **Safe Download Handling:** Basename-only filename sanitization, symlink/traversal rejection via `O_NOFOLLOW`, collision numbering ` (N)`, and executable confirmation prompts before opening installers/scripts.

---

## Quick Installation (Current Device / User)

Install directly to `~/.local/bin/banyux-rust-browser` with icons and `.desktop` launcher (does not overwrite your system default browser):

```bash
bash scripts/install.sh --user
```

Uninstall cleanly:

```bash
bash scripts/uninstall.sh --user
```

Build a `.deb` package (`dist/banyux-rust-browser_<version>_amd64.deb`):

```bash
bash scripts/build-deb.sh
```

---

## CLI Usage & Shortcuts

```bash
banyux-rust-browser [OPTIONS] [URL]...
```

- `--private`: Open an ephemeral Private Browsing window
- `--profile <NAME>`: Open or focus a specific isolated profile window
- `--status-json`: Print machine-readable profile & configuration JSON (works headless)
- `--doctor`: Verify runtime configuration and WebKitGTK library status
- `--no-maximize`: Launch without maximizing the window

### Keyboard Shortcuts

- `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T`: New tab / Close tab / Reopen closed tab
- `Ctrl+Tab` / `Ctrl+Shift+Tab`: Next / Previous tab
- `Ctrl+L` / `Alt+D` / `F6`: Focus omnibox
- `Ctrl+R` / `F5`: Reload or stop loading
- `Ctrl+F` / `Esc`: Find in page / Close find bar
- `Ctrl+D`: Toggle bookmark
- `Ctrl+H` / `Ctrl+J`: History / Downloads
- `Ctrl+Shift+N`: New Private Window
- `Ctrl++` / `Ctrl+-` / `Ctrl+0`: Zoom in / out / reset
- `F11` / `F12`: Fullscreen / Developer Tools

---

## Measured Performance (Intel Celeron N4020)

- **Stripped Binary:** `3.2 MiB` | **Debian `.deb`:** `1.4 MiB`
- **Median Cold-Process Launch + Window Ready (`--quit-after-ms 1`):** `1733.7 ms`
- **1-Tab Idle Physical Memory (PSS):** `133.7 MiB` (`281.1 MiB` sum RSS across 8 sandboxed processes)
- **5-Tab Live Physical Memory (PSS):** `261.0 MiB` (`856.3 MiB` sum RSS across 32 sandboxed processes)

See [docs/PERFORMANCE.md](docs/PERFORMANCE.md) for full process-by-process breakdown.
