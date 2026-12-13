// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use crate::config::{BrowserConfig, SearchEngineKind, ThemePreference, APP_ID, APP_NAME};
use crate::storage::{BookmarkEntry, DownloadEntry, HistoryEntry};
use std::fmt::Write as _;

/// Snapshot passed to offline `banyux://` page renderers.
#[derive(Debug, Clone)]
pub struct InternalPageData {
    pub config: BrowserConfig,
    pub profile_name: String,
    pub profiles: Vec<String>,
    pub is_private: bool,
    pub bookmarks: Vec<BookmarkEntry>,
    pub history: Vec<HistoryEntry>,
    pub downloads: Vec<DownloadEntry>,
    pub version: String,
}

/// Warning interstitial kinds handled locally inside WebKit tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WarningPageKind {
    HttpOnlyFallback,
    UntrustedCertificate,
}

/// Escapes special HTML characters so untrusted URLs, titles, or errors cannot inject markup.
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Validates that a stored URL is safe to emit inside an internal `banyux://` anchor `href`.
/// Blocks `javascript:`, `data:`, and other non-navigable schemes while escaping HTML characters.
pub fn safe_navigable_href(url: &str) -> String {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("banyux://")
    {
        escape_html(trimmed)
    } else {
        "#".to_string()
    }
}

fn page_shell(
    title: &str,
    active_route: &str,
    is_private: bool,
    body: &str,
    script: &str,
) -> String {
    let safe_title = escape_html(title);
    let badge = if is_private {
        r#"<span class="pill private">Private Session</span>"#
    } else {
        r#"<span class="pill">BANYUX Blue</span>"#
    };
    let nav_links = [
        ("newtab", "banyux://newtab/", "New Tab"),
        ("bookmarks", "banyux://bookmarks/", "Bookmarks"),
        ("history", "banyux://history/", "History"),
        ("downloads", "banyux://downloads/", "Downloads"),
        ("settings", "banyux://settings/", "Settings"),
        ("about", "banyux://about/", "About"),
    ];
    let mut nav_html = String::new();
    for (key, href, label) in nav_links {
        let cls = if key == active_route {
            "nav active"
        } else {
            "nav"
        };
        let _ = write!(nav_html, r#"<a class="{cls}" href="{href}">{label}</a>"#);
    }

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self' data:;">
<title>{safe_title}</title>
<style>
:root {{
  color-scheme: dark;
  --bg: #0b1220;
  --surface: #111c2d;
  --surface-2: #17253b;
  --border: #243652;
  --text: #e2e8f0;
  --muted: #94a3b8;
  --accent: #2563eb;
  --accent-2: #0ea5e9;
  --danger: #ef4444;
  --warn: #f59e0b;
}}
* {{ box-sizing: border-box; }}
html, body {{
  margin: 0; padding: 0;
  background: var(--bg); color: var(--text);
  font-family: Inter, "Noto Sans", system-ui, -apple-system, sans-serif;
  font-size: 14px; line-height: 1.5;
}}
a {{ color: #60a5fa; text-decoration: none; }}
a:hover {{ text-decoration: underline; }}
.topbar {{
  display: flex; align-items: center; justify-content: space-between; gap: 12px;
  padding: 12px 24px; background: var(--surface); border-bottom: 1px solid var(--border);
  flex-wrap: wrap;
}}
.brand {{ display: flex; align-items: center; gap: 10px; font-weight: 700; letter-spacing: 0.2px; }}
.dot {{ width: 10px; height: 10px; border-radius: 50%; background: linear-gradient(135deg, var(--accent), var(--accent-2)); }}
.pill {{
  font-size: 11px; font-weight: 600; padding: 2px 9px; border-radius: 999px;
  background: rgba(37,99,235,0.18); color: #93c5fd; border: 1px solid rgba(37,99,235,0.38);
}}
.pill.private {{ background: rgba(139,92,246,0.22); color: #ddd6fe; border-color: rgba(139,92,246,0.45); }}
.navwrap {{ display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }}
.nav {{
  padding: 6px 12px; border-radius: 8px; color: var(--muted); font-weight: 500;
  border: 1px solid transparent;
}}
.nav:hover {{ background: var(--surface-2); color: var(--text); text-decoration: none; }}
.nav.active {{ background: rgba(37,99,235,0.2); color: #dbeafe; border-color: rgba(37,99,235,0.45); }}
.container {{ max-width: 980px; margin: 28px auto; padding: 0 20px 40px; }}
.card {{
  background: var(--surface); border: 1px solid var(--border); border-radius: 12px;
  padding: 20px; margin-bottom: 18px; min-width: 0; overflow: hidden;
}}
h1 {{ margin: 0 0 8px; font-size: 22px; }}
h2 {{ margin: 0 0 12px; font-size: 16px; color: #dbeafe; }}
.muted {{ color: var(--muted); font-size: 13px; }}
.search-row {{ display: flex; gap: 10px; margin-top: 14px; }}
input[type="text"], input[type="search"], select {{
  width: 100%; background-color: var(--bg); color: var(--text); border: 1px solid var(--border);
  border-radius: 9px; padding: 10px 14px; font-size: 14px; outline: none;
  appearance: none; -webkit-appearance: none;
}}
select option {{
  background-color: var(--surface);
  color: var(--text);
}}
input:focus, select:focus {{ border-color: var(--accent-2); }}
.btn {{
  display: inline-flex; align-items: center; justify-content: center; gap: 6px;
  padding: 9px 15px; border-radius: 9px; border: 1px solid var(--border);
  background: var(--surface-2); color: var(--text); font-weight: 600; font-size: 13px; cursor: pointer;
}}
.btn:hover {{ border-color: var(--accent-2); }}
.btn.primary {{ background: var(--accent); border-color: var(--accent); color: #ffffff; }}
.btn.danger {{ background: rgba(239,68,68,0.16); border-color: rgba(239,68,68,0.45); color: #fecaca; }}
.grid {{ display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 12px; }}
.tile {{
  display: flex; flex-direction: column; gap: 4px; padding: 13px 14px; border-radius: 10px;
  background: var(--surface-2); border: 1px solid var(--border); min-width: 0;
}}
.tile:hover {{ border-color: var(--accent-2); text-decoration: none; }}
.tile-title {{ font-weight: 600; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
.tile-sub {{ font-size: 12px; color: var(--muted); overflow-wrap: anywhere; }}
.row-list {{ display: flex; flex-direction: column; gap: 10px; }}
.item-row {{
  display: flex; align-items: flex-start; justify-content: space-between; gap: 14px;
  padding: 12px 14px; border-radius: 10px; background: var(--surface-2); border: 1px solid var(--border);
  min-width: 0;
}}
.item-main {{ flex: 1 1 auto; min-width: 0; }}
.item-title {{ font-weight: 600; color: var(--text); overflow-wrap: anywhere; }}
.item-url {{
  font-size: 12px; color: var(--muted); margin-top: 2px;
  overflow-wrap: anywhere; word-break: break-word;
}}
.row-header {{ display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 14px; flex-wrap: wrap; }}
.form-row {{
  display: flex; align-items: center; justify-content: space-between; gap: 16px;
  padding: 12px 0; border-bottom: 1px solid var(--border);
}}
.form-row:last-child {{ border-bottom: none; }}
.switch {{ width: 18px; height: 18px; accent-color: var(--accent); }}
</style>
</head>
<body>
<header class="topbar">
  <div class="brand"><span class="dot"></span><span>{APP_NAME}</span>{badge}</div>
  <nav class="navwrap">{nav_html}</nav>
</header>
<main class="container">
{body}
</main>
<script>
const postBridge = (payload) => {{
  if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.banyuxBridge) {{
    window.webkit.messageHandlers.banyuxBridge.postMessage(payload);
  }}
}};
{script}
</script>
</body>
</html>"#
    )
}

fn format_bytes(bytes: i64) -> String {
    if bytes < 0 {
        return "Unknown".to_string();
    }
    let b = bytes as f64;
    if b < 1024.0 {
        format!("{bytes} B")
    } else if b < 1024.0 * 1024.0 {
        format!("{:.1} KiB", b / 1024.0)
    } else if b < 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} MiB", b / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GiB", b / (1024.0 * 1024.0 * 1024.0))
    }
}

fn render_newtab(snapshot: &InternalPageData) -> String {
    let engine_label = escape_html(snapshot.config.default_search_engine.label());
    let profile_label = escape_html(&snapshot.profile_name);
    let quick_links = [
        ("YouTube", "https://www.youtube.com/"),
        ("GitHub", "https://github.com/"),
        ("Google", "https://www.google.com/"),
        ("Wikipedia", "https://www.wikipedia.org/"),
        ("ArchWiki", "https://wiki.archlinux.org/"),
        ("Downloads", "banyux://downloads/"),
        ("Bookmarks", "banyux://bookmarks/"),
        ("Settings", "banyux://settings/"),
    ];
    let mut quick_html = String::new();
    for (name, url) in quick_links {
        let _ = write!(
            quick_html,
            r#"<a class="tile" href="{url}"><span class="tile-title">{name}</span><span class="tile-sub">{url}</span></a>"#
        );
    }

    let mut bm_html = String::new();
    if snapshot.bookmarks.is_empty() {
        bm_html.push_str(r#"<p class="muted">No bookmarks saved yet. Press Ctrl+D on any page to bookmark it.</p>"#);
    } else {
        bm_html.push_str(r#"<div class="grid">"#);
        for bm in snapshot.bookmarks.iter().take(6) {
            let t = escape_html(&bm.title);
            let u = escape_html(&bm.url);
            let href = safe_navigable_href(&bm.url);
            let _ = write!(
                bm_html,
                r#"<a class="tile" href="{href}"><span class="tile-title">{t}</span><span class="tile-sub">{u}</span></a>"#
            );
        }
        bm_html.push_str("</div>");
    }

    let mut recent_html = String::new();
    if snapshot.is_private {
        recent_html.push_str(
            r#"<p class="muted">Private window active. History is not recorded to disk.</p>"#,
        );
    } else if snapshot.history.is_empty() {
        recent_html.push_str(r#"<p class="muted">No recently visited sites yet.</p>"#);
    } else {
        recent_html.push_str(r#"<div class="grid">"#);
        for h in snapshot.history.iter().take(6) {
            let t = escape_html(&h.title);
            let u = escape_html(&h.url);
            let href = safe_navigable_href(&h.url);
            let _ = write!(
                recent_html,
                r#"<a class="tile" href="{href}"><span class="tile-title">{t}</span><span class="tile-sub">{u}</span></a>"#
            );
        }
        recent_html.push_str("</div>");
    }

    let body = format!(
        r#"<section class="card">
  <h1>{APP_NAME}</h1>
  <p class="muted">Profile: <strong>{profile_label}</strong> | Search: <strong>{engine_label}</strong> | HTTPS-First: <strong>{}</strong> | Shield: <strong>{}</strong></p>
  <form id="nt-search-form" class="search-row">
    <input id="nt-query" type="search" placeholder="Search with {engine_label} or enter URL..." autofocus>
    <button type="submit" class="btn primary">Go</button>
  </form>
</section>
<section class="card">
  <h2>Quick Links</h2>
  <div class="grid">{quick_html}</div>
</section>
<section class="card">
  <div class="row-header"><h2>Bookmarks</h2><a class="btn" href="banyux://bookmarks/">Manage</a></div>
  {bm_html}
</section>
<section class="card">
  <div class="row-header"><h2>Recently Visited</h2><a class="btn" href="banyux://history/">All History</a></div>
  {recent_html}
</section>"#,
        if snapshot.config.https_first {
            "On"
        } else {
            "Off"
        },
        if snapshot.config.adblock_enabled {
            "On"
        } else {
            "Off"
        },
    );

    let script = r#"
document.getElementById("nt-search-form").addEventListener("submit", (e) => {
  e.preventDefault();
  const q = document.getElementById("nt-query").value.trim();
  if (q) postBridge({ action: "navigate", input: q });
});"#;
    page_shell("New Tab", "newtab", snapshot.is_private, &body, script)
}

fn render_bookmarks(snapshot: &InternalPageData) -> String {
    let mut rows = String::new();
    if snapshot.bookmarks.is_empty() {
        rows.push_str(r#"<p class="muted">No bookmarks saved in this profile.</p>"#);
    } else {
        for bm in &snapshot.bookmarks {
            let t = escape_html(&bm.title);
            let u = escape_html(&bm.url);
            let href = safe_navigable_href(&bm.url);
            let _ = write!(
                rows,
                r#"<div class="item-row">
  <div class="item-main"><div class="item-title"><a href="{href}">{t}</a></div><div class="item-url">{u}</div></div>
  <button class="btn danger bm-del" data-url="{u}">Delete</button>
</div>"#
            );
        }
    }

    let body = format!(
        r#"<section class="card">
  <div class="row-header"><h1>Bookmarks</h1><span class="muted">{} saved</span></div>
  <div class="row-list">{rows}</div>
</section>"#,
        snapshot.bookmarks.len()
    );
    let script = r#"
document.querySelectorAll(".bm-del").forEach((btn) => {
  btn.addEventListener("click", () => {
    postBridge({ action: "remove_bookmark", url: btn.dataset.url });
  });
});"#;
    page_shell("Bookmarks", "bookmarks", snapshot.is_private, &body, script)
}

fn render_history(snapshot: &InternalPageData) -> String {
    let mut rows = String::new();
    if snapshot.is_private {
        rows.push_str(r#"<p class="muted">History recording is disabled in Private mode.</p>"#);
    } else if snapshot.history.is_empty() {
        rows.push_str(r#"<p class="muted">Your browsing history is empty.</p>"#);
    } else {
        for entry in snapshot.history.iter().take(200) {
            let t = escape_html(&entry.title);
            let u = escape_html(&entry.url);
            let href = safe_navigable_href(&entry.url);
            let id = entry.id;
            let visits = entry.visit_count;
            let _ = write!(
                rows,
                r#"<div class="item-row hist-row" data-text="{t} {u}">
  <div class="item-main">
    <div class="item-title"><a href="{href}">{t}</a></div>
    <div class="item-url">{u} ({visits} visits)</div>
  </div>
  <button class="btn danger hist-del" data-id="{id}">Remove</button>
</div>"#
            );
        }
    }

    let body = format!(
        r#"<section class="card">
  <div class="row-header">
    <h1>Browsing History</h1>
    <button id="clear-history" class="btn danger">Clear All History</button>
  </div>
  <div class="search-row" style="margin-bottom:14px;">
    <input id="hist-filter" type="search" placeholder="Filter history by title or URL...">
  </div>
  <div class="row-list">{rows}</div>
</section>"#
    );
    let script = r#"
const filterInput = document.getElementById("hist-filter");
if (filterInput) {
  filterInput.addEventListener("input", () => {
    const q = filterInput.value.toLowerCase();
    document.querySelectorAll(".hist-row").forEach((row) => {
      const hay = (row.dataset.text || "").toLowerCase();
      row.style.display = hay.includes(q) ? "flex" : "none";
    });
  });
}
document.querySelectorAll(".hist-del").forEach((btn) => {
  btn.addEventListener("click", () => {
    postBridge({ action: "delete_history", id: Number(btn.dataset.id) });
  });
});
const clearBtn = document.getElementById("clear-history");
if (clearBtn) {
  clearBtn.addEventListener("click", () => postBridge({ action: "clear_history" }));
}"#;
    page_shell("History", "history", snapshot.is_private, &body, script)
}

fn render_downloads(snapshot: &InternalPageData) -> String {
    let mut rows = String::new();
    if snapshot.downloads.is_empty() {
        rows.push_str(r#"<p class="muted">No downloads recorded yet.</p>"#);
    } else {
        for dl in snapshot.downloads.iter().take(100) {
            let fname = escape_html(&dl.filename);
            let url = escape_html(&dl.url);
            let dest = escape_html(&dl.dest_path);
            let status = escape_html(&dl.status);
            let rec = format_bytes(dl.received_bytes);
            let err = dl
                .error_message
                .as_deref()
                .map(|m| format!(" | Error: {}", escape_html(m)))
                .unwrap_or_default();
            let _ = write!(
                rows,
                r#"<div class="item-row">
  <div class="item-main">
    <div class="item-title">{fname} <span class="pill">{status}</span></div>
    <div class="item-url">{dest} ({rec}{err})</div>
    <div class="item-url">Source: {url}</div>
  </div>
</div>"#
            );
        }
    }

    let body = format!(
        r#"<section class="card">
  <div class="row-header">
    <h1>Downloads</h1>
    <button id="open-dl-dir" class="btn">Open Downloads Folder</button>
  </div>
  <div class="row-list">{rows}</div>
</section>"#
    );
    let script = r#"
document.getElementById("open-dl-dir").addEventListener("click", () => {
  postBridge({ action: "open_downloads_dir" });
});"#;
    page_shell("Downloads", "downloads", snapshot.is_private, &body, script)
}

fn render_settings(snapshot: &InternalPageData) -> String {
    let cfg = &snapshot.config;
    let mut engine_opts = String::new();
    for kind in [
        SearchEngineKind::Google,
        SearchEngineKind::DuckDuckGo,
        SearchEngineKind::Bing,
        SearchEngineKind::Brave,
    ] {
        let slug = kind.slug();
        let label = escape_html(kind.label());
        let sel = if kind == cfg.default_search_engine {
            " selected"
        } else {
            ""
        };
        let _ = write!(
            engine_opts,
            r#"<option value="{slug}"{sel}>{label}</option>"#
        );
    }

    let mut theme_opts = String::new();
    for theme in [
        ThemePreference::Dark,
        ThemePreference::Light,
        ThemePreference::System,
    ] {
        let slug = theme.slug();
        let label = escape_html(theme.label());
        let sel = if theme == cfg.theme { " selected" } else { "" };
        let _ = write!(
            theme_opts,
            r#"<option value="{slug}"{sel}>{label}</option>"#
        );
    }

    let mut profile_opts = String::new();
    for prof in &snapshot.profiles {
        let p = escape_html(prof);
        let sel = if *prof == snapshot.profile_name {
            " selected"
        } else {
            ""
        };
        let _ = write!(profile_opts, r#"<option value="{p}"{sel}>{p}</option>"#);
    }

    let https_chk = if cfg.https_first { " checked" } else { "" };
    let adb_chk = if cfg.adblock_enabled { " checked" } else { "" };
    let restore_chk = if cfg.restore_session { " checked" } else { "" };

    let body = format!(
        r#"<section class="card">
  <h1>Settings</h1>
  <p class="muted">Changes apply immediately and save atomically to TOML config.</p>
  <div class="form-row">
    <div><strong>Default Search Engine</strong><div class="muted">Used for New Tab and Omnibox searches</div></div>
    <div style="min-width:220px;"><select id="set-engine">{engine_opts}</select></div>
  </div>
  <div class="form-row">
    <div><strong>Appearance Theme</strong><div class="muted">BANYUX Blue dark slate or light theme</div></div>
    <div style="min-width:220px;"><select id="set-theme">{theme_opts}</select></div>
  </div>
  <div class="form-row">
    <div><strong>HTTPS-First Mode</strong><div class="muted">Upgrade public HTTP URLs automatically (local LAN/localhost exempt)</div></div>
    <input id="set-https" class="switch" type="checkbox"{https_chk}>
  </div>
  <div class="form-row">
    <div><strong>Built-in Ad &amp; Tracker Shield</strong><div class="muted">Block common third-party trackers inside WebKit</div></div>
    <input id="set-adblock" class="switch" type="checkbox"{adb_chk}>
  </div>
  <div class="form-row">
    <div><strong>Restore Previous Tabs</strong><div class="muted">Reopen your previous tabs when launching a profile window</div></div>
    <input id="set-restore" class="switch" type="checkbox"{restore_chk}>
  </div>
  <div style="margin-top:16px; display:flex; gap:10px;">
    <button id="save-settings" class="btn primary">Save Settings</button>
    <span id="save-status" class="muted" style="align-self:center;"></span>
  </div>
</section>
<section class="card">
  <h2>Profiles &amp; Private Browsing</h2>
  <div class="form-row">
    <div><strong>Active Profile</strong><div class="muted">Each profile owns isolated cookies, storage, history, and bookmarks</div></div>
    <div style="display:flex; gap:8px; align-items:center;">
      <select id="switch-profile-select">{profile_opts}</select>
      <button id="switch-profile-btn" class="btn">Open Window</button>
    </div>
  </div>
  <div class="form-row">
    <div><strong>Create New Profile</strong><div class="muted">Alphanumeric names, dashes, and underscores</div></div>
    <div style="display:flex; gap:8px; align-items:center;">
      <input id="new-profile-name" type="text" placeholder="e.g. work">
      <button id="create-profile-btn" class="btn">Create &amp; Open</button>
    </div>
  </div>
  <div style="margin-top:14px;">
    <button id="open-private-btn" class="btn">New Private Window</button>
  </div>
</section>"#
    );

    let script = r#"
document.getElementById("save-settings").addEventListener("click", () => {
  postBridge({
    action: "save_settings",
    default_search_engine: document.getElementById("set-engine").value,
    theme: document.getElementById("set-theme").value,
    https_first: document.getElementById("set-https").checked,
    adblock_enabled: document.getElementById("set-adblock").checked,
    restore_session: document.getElementById("set-restore").checked
  });
  document.getElementById("save-status").textContent = "Saved.";
});
document.getElementById("switch-profile-btn").addEventListener("click", () => {
  postBridge({ action: "switch_profile", profile: document.getElementById("switch-profile-select").value });
});
document.getElementById("create-profile-btn").addEventListener("click", () => {
  const name = document.getElementById("new-profile-name").value.trim();
  if (name) postBridge({ action: "create_profile", profile: name });
});
document.getElementById("open-private-btn").addEventListener("click", () => {
  postBridge({ action: "new_private_window" });
});"#;
    page_shell("Settings", "settings", snapshot.is_private, &body, script)
}

fn render_about(snapshot: &InternalPageData) -> String {
    let ver = escape_html(&snapshot.version);
    let profile = escape_html(&snapshot.profile_name);
    let mode = if snapshot.is_private {
        "Ephemeral Private Session"
    } else {
        "Persistent Profile"
    };
    let body = format!(
        r#"<section class="card">
  <h1>{APP_NAME}</h1>
  <p class="muted">Ultra-lightweight native Linux desktop browser built in Rust + GTK4 + WebKitGTK 6.0.</p>
  <div class="form-row"><span>Version</span><strong>{ver}</strong></div>
  <div class="form-row"><span>Application ID</span><strong>{APP_ID}</strong></div>
  <div class="form-row"><span>Active Profile</span><strong>{profile} ({mode})</strong></div>
  <div class="form-row"><span>License</span><strong>GPL-3.0-or-later</strong></div>
  <div class="form-row"><span>Security Guarantees</span><strong>WebKit Process Sandbox, Local SQLite Storage, Strict CSP Internal UI</strong></div>
</section>"#
    );
    page_shell("About", "about", snapshot.is_private, &body, "")
}

/// Renders HTML and window title for any `banyux://` internal URI.
pub fn render_internal_page(uri: &str, snapshot: &InternalPageData) -> (String, &'static str) {
    let route = uri
        .trim_start_matches("banyux://")
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("newtab")
        .to_ascii_lowercase();

    match route.as_str() {
        "" | "newtab" => (render_newtab(snapshot), "New Tab"),
        "bookmarks" => (render_bookmarks(snapshot), "Bookmarks"),
        "history" => (render_history(snapshot), "History"),
        "downloads" => (render_downloads(snapshot), "Downloads"),
        "settings" => (render_settings(snapshot), "Settings"),
        "about" => (render_about(snapshot), "About BANYUX Rust Browser"),
        _ => (render_newtab(snapshot), "New Tab"),
    }
}

/// Renders interactive HTTP-Fallback or Untrusted-Certificate warning interstitials.
pub fn render_warning_page(kind: WarningPageKind, target_uri: &str, detail: &str) -> String {
    let safe_target = escape_html(target_uri);
    let safe_detail = escape_html(detail);
    let (heading, subtitle, button_label, action_name) = match kind {
        WarningPageKind::HttpOnlyFallback => (
            "HTTPS Connection Not Available",
            "HTTPS-First mode could not establish an encrypted connection to this site.",
            "Continue to HTTP Site",
            "allow_http_once",
        ),
        WarningPageKind::UntrustedCertificate => (
            "Untrusted Security Certificate",
            "This site presented a certificate that could not be verified by system roots.",
            "Allow for This Session",
            "allow_tls_session",
        ),
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline';">
<title>{heading}</title>
<style>
body {{
  margin: 0; background: #0b1220; color: #e2e8f0;
  font-family: Inter, system-ui, sans-serif; display: flex; justify-content: center; padding: 48px 20px;
}}
.panel {{
  max-width: 640px; width: 100%; background: #111c2d; border: 1px solid #243652;
  border-top: 4px solid #f59e0b; border-radius: 12px; padding: 26px; overflow: hidden;
}}
h1 {{ margin: 0 0 10px; font-size: 21px; color: #fde68a; }}
p {{ margin: 0 0 12px; color: #cbd5e1; line-height: 1.5; }}
.detail {{
  background: #0b1220; border: 1px solid #243652; border-radius: 8px;
  padding: 12px; font-family: monospace; font-size: 12px; color: #94a3b8;
  overflow-wrap: anywhere; margin-bottom: 18px;
}}
.actions {{ display: flex; gap: 10px; flex-wrap: wrap; }}
.btn {{
  padding: 9px 16px; border-radius: 9px; border: 1px solid #334155;
  background: #1e293b; color: #f8fafc; font-weight: 600; cursor: pointer;
}}
.btn.primary {{ background: #2563eb; border-color: #2563eb; }}
.btn.warn {{ background: rgba(245,158,11,0.16); border-color: rgba(245,158,11,0.5); color: #fde68a; }}
</style>
</head>
<body>
<div class="panel">
  <h1>{heading}</h1>
  <p>{subtitle}</p>
  <div class="detail">Target: {safe_target}<br>Detail: {safe_detail}</div>
  <div class="actions">
    <button id="go-back" class="btn primary">Go Back</button>
    <button id="proceed-btn" class="btn warn" data-target="{safe_target}" data-action="{action_name}">{button_label}</button>
  </div>
</div>
<script>
const postBridge = (payload) => {{
  if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.banyuxBridge) {{
    window.webkit.messageHandlers.banyuxBridge.postMessage(payload);
  }}
}};
document.getElementById("go-back").addEventListener("click", () => postBridge({{ action: "go_back" }}));
document.getElementById("proceed-btn").addEventListener("click", (e) => {{
  const el = e.currentTarget;
  postBridge({{ action: el.dataset.action, url: el.dataset.target }});
}});
</script>
</body>
</html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::safe_navigable_href;

    #[test]
    fn safe_navigable_href_blocks_script_and_data_uris() {
        assert_eq!(safe_navigable_href("javascript:alert(1)"), "#");
        assert_eq!(safe_navigable_href("  JaVaScRiPt:alert(1)"), "#");
        assert_eq!(
            safe_navigable_href("data:text/html,<script>1</script>"),
            "#"
        );
        assert_eq!(
            safe_navigable_href("https://example.com/q?a=1&b=2"),
            "https://example.com/q?a=1&amp;b=2"
        );
        assert_eq!(
            safe_navigable_href("http://localhost:8080/"),
            "http://localhost:8080/"
        );
        assert_eq!(
            safe_navigable_href("banyux://settings/"),
            "banyux://settings/"
        );
    }
}
