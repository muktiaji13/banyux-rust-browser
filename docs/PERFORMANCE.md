# BANYUX Rust Browser (Beta) Performance Measurements

All benchmarks below were directly measured on target low-end hardware using the stripped `--release` binary (`/home/mukti/.local/bin/banyux-rust-browser`, `3.2 MiB`) under `xvfb-run -a -s "-screen 0 1366x800x24"`.

## Test Environment

- **CPU:** Intel(R) Celeron(R) N4020 CPU @ 1.10GHz (2 cores / 2 threads)
- **Memory:** 7.6 GiB RAM
- **Engine:** WebKitGTK `2.54.3` + GTK `4.24.2`
- **Renderer Configuration:** `GSK_RENDERER=cairo` with `WEBKIT_DISABLE_DMABUF_RENDERER=1` fallback when unset
- **Binary Footprint (stripped):** `3.2 MiB` (`banyux-rust-browser`)
- **Debian Package Footprint (`.deb`):** `1.4 MiB` (`banyux-rust-browser_0.1.0_amd64.deb`)

## Cold-Process Launch + Window Init Latency

Measured across 3 fresh isolated `$HOME` runs (`banyux-rust-browser --no-maximize --quit-after-ms 1 banyux://newtab/`):

- **Run 1:** `1479.6 ms`
- **Run 2:** `1733.7 ms`
- **Run 3:** `2159.9 ms`
- **Median (end-to-end launch + GTK4/WebKit init + clean exit):** `1733.7 ms`

## Memory Usage (RSS vs Physical PSS via `/proc/<pid>/smaps_rollup`)

WebKitGTK enforces strict multi-process sandboxing (`bwrap` + `xdg-dbus-proxy` + `WebKitNetworkProcess` + per-tab `WebKitWebProcess`). Because shared C/GTK/WebKit shared objects appear in each child's RSS, **PSS (Proportional Set Size)** reflects actual physical RAM consumed across the process tree.

| Scenario | Process Count | Sum RSS (MiB) | Physical PSS (MiB) | Notes |
| --- | ---: | ---: | ---: | --- |
| 1-Tab Idle (`banyux://newtab/`, settled) | 8 | 281.1 MiB | 133.7 MiB | Main UI `94.8 MiB` PSS + `WebKitNetworkProcess` `19.4 MiB` + `WebKitWebProcess` `18.4 MiB` + sandbox helpers |
| 5-Tab Live (`newtab`, `bookmarks`, `history`, `downloads`, `settings`) | 32 | 856.3 MiB | 261.0 MiB | Main UI `99.8 MiB` PSS + `WebKitNetworkProcess` `16.4 MiB` + 5 live `WebKitWebProcess` tabs (`26.3-29.3 MiB` PSS each) |

## Architectural Observations

1. **Multi-Tab Stability Without Reloading:** Tabs reside in a single `gtk4::Stack` (`set_visible_child_name`), preserving scroll state and DOM state cleanly on switch (~26-30 MiB PSS per live WebKit tab) without destroying or reloading tabs.
2. **Cairo GSK + DMA-BUF Guard:** Under `GSK_RENDERER=cairo` (or X11/Xvfb displays without DRI3), leaving WebKitGTK's DMA-BUF renderer enabled causes white/blank webview backing textures. Automatically defaulting `WEBKIT_DISABLE_DMABUF_RENDERER=1` alongside `GSK_RENDERER=cairo` prevents blank viewports reliably.
3. **Ad & Tracker Filter Note:** WebKit's `UserContentFilterStore` rejects `|` disjunctions inside `url-filter` regexes; rules in `crates/rustbrowser-core/src/adblock.rs` avoid disjunctions so native compilation succeeds cleanly.
