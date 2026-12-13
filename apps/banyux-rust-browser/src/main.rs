// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use rustbrowser_core::config::{
    sanitize_profile_name, AppPaths, BrowserConfig, APP_ID, APP_NAME, BIN_NAME,
};
use rustbrowser_core::omnibox::{resolve_omnibox_input, OmniboxResolution};
use rustbrowser_core::pages::{render_internal_page, InternalPageData};
use rustbrowser_core::storage::ProfileStore;
use rustbrowser_ui::window::{BrowserWindow, WindowLaunchOptions};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
enum EarlyExitAction {
    Help,
    Version,
    Doctor,
    StatusJson,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    early_exit: Option<EarlyExitAction>,
    private: bool,
    profile: Option<String>,
    no_maximize: bool,
    quit_after_ms: Option<u64>,
    urls: Vec<String>,
}

fn parse_cli_args<I, S>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut opts = CliOptions {
        early_exit: None,
        private: false,
        profile: None,
        no_maximize: false,
        quit_after_ms: None,
        urls: Vec::new(),
    };

    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        match s {
            "-h" | "--help" => opts.early_exit = Some(EarlyExitAction::Help),
            "-V" | "--version" => opts.early_exit = Some(EarlyExitAction::Version),
            "--doctor" => opts.early_exit = Some(EarlyExitAction::Doctor),
            "--status-json" => opts.early_exit = Some(EarlyExitAction::StatusJson),
            "--private" => opts.private = true,
            "--no-maximize" => opts.no_maximize = true,
            "--profile" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--profile requires a profile name".to_string())?;
                let clean = sanitize_profile_name(val.as_ref())
                    .ok_or_else(|| format!("invalid profile name: '{}'", val.as_ref()))?;
                opts.profile = Some(clean);
            }
            "--quit-after-ms" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--quit-after-ms requires milliseconds".to_string())?;
                let ms = val
                    .as_ref()
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --quit-after-ms value: '{}'", val.as_ref()))?;
                opts.quit_after_ms = Some(ms);
            }
            other if other.starts_with("--profile=") => {
                let raw = &other["--profile=".len()..];
                let clean = sanitize_profile_name(raw)
                    .ok_or_else(|| format!("invalid profile name: '{raw}'"))?;
                opts.profile = Some(clean);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {other}"));
            }
            url_or_query => opts.urls.push(url_or_query.to_string()),
        }
    }
    Ok(opts)
}

fn check_non_root_uid(uid: u32) -> Result<(), &'static str> {
    if uid == 0 {
        Err("BANYUX Rust Browser refuses to run as root for WebKit sandbox safety.")
    } else {
        Ok(())
    }
}

fn print_help() {
    println!(
        "{APP_NAME} ({BIN_NAME})
Native lightweight Linux browser built with Rust, GTK4, and WebKitGTK 6.0.

USAGE:
    {BIN_NAME} [OPTIONS] [URL]...

OPTIONS:
    -h, --help                Print help information
    -V, --version             Print version information
        --doctor              Print environment and configuration diagnostics
        --status-json         Print machine-readable profile and config status JSON
        --private             Open an ephemeral Private Browsing window
        --profile <NAME>      Open or focus the specified isolated profile
        --no-maximize         Do not start maximized
        --quit-after-ms <MS>  Exit automatically after MS milliseconds (for smoke tests)"
    );
}

fn print_version() {
    println!("{BIN_NAME} {}", env!("CARGO_PKG_VERSION"));
}

fn print_status_json(paths: &AppPaths) {
    let cfg = BrowserConfig::load_or_default(&paths.config_file);
    let (wk_maj, wk_min, wk_mic) = unsafe {
        (
            webkit6::ffi::webkit_get_major_version(),
            webkit6::ffi::webkit_get_minor_version(),
            webkit6::ffi::webkit_get_micro_version(),
        )
    };
    let uid = unsafe { libc::geteuid() };
    let payload = serde_json::json!({
        "app_id": APP_ID,
        "app_name": APP_NAME,
        "binary": BIN_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "non_root_uid": uid,
        "webkit_version": format!("{wk_maj}.{wk_min}.{wk_mic}"),
        "sandbox_enabled": true,
        "active_profile": cfg.active_profile,
        "search_engine": cfg.default_search_engine.slug(),
        "theme": cfg.theme.slug(),
        "https_first": cfg.https_first,
        "adblock_enabled": cfg.adblock_enabled,
        "restore_session": cfg.restore_session,
        "profiles": paths.list_profiles(),
        "profiles_dir": paths.profiles_dir,
        "config_file": paths.config_file,
        "data_dir": paths.data_dir,
        "cache_dir": paths.cache_dir,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
    );
}

fn print_doctor(paths: &AppPaths) {
    let cfg = BrowserConfig::load_or_default(&paths.config_file);
    println!("app_name: {APP_NAME}");
    println!("app_id: {APP_ID}");
    println!("version: {}", env!("CARGO_PKG_VERSION"));
    println!("config_ok: true");
    println!("config_file: {}", paths.config_file.display());
    println!("profiles_dir: {}", paths.profiles_dir.display());
    println!("profiles: {:?}", paths.list_profiles());
    println!("active_profile: {}", cfg.active_profile);
    let (wk_maj, wk_min, wk_mic) = unsafe {
        (
            webkit6::ffi::webkit_get_major_version(),
            webkit6::ffi::webkit_get_minor_version(),
            webkit6::ffi::webkit_get_micro_version(),
        )
    };
    println!("webkitgtk_version: {wk_maj}.{wk_min}.{wk_mic}");
}

fn register_banyux_scheme(paths: &AppPaths) {
    let Some(ctx) = webkit6::WebContext::default() else {
        return;
    };
    if let Some(sec) = ctx.security_manager() {
        sec.register_uri_scheme_as_secure("banyux");
        sec.register_uri_scheme_as_display_isolated("banyux");
    }

    let scheme_paths = paths.clone();
    ctx.register_uri_scheme("banyux", move |request| {
        let uri = request
            .uri()
            .map(|u| u.to_string())
            .unwrap_or_else(|| "banyux://newtab/".to_string());
        let cfg = BrowserConfig::load_or_default(&scheme_paths.config_file);
        let prof_name =
            sanitize_profile_name(&cfg.active_profile).unwrap_or_else(|| "Default".to_string());
        let db_path = scheme_paths.profile_dir(&prof_name).join("profile.db");
        let store = ProfileStore::open(&db_path).ok();
        let snapshot = InternalPageData {
            config: cfg,
            profile_name: prof_name,
            profiles: scheme_paths.list_profiles(),
            is_private: false,
            bookmarks: store
                .as_ref()
                .and_then(|s| s.list_bookmarks().ok())
                .unwrap_or_default(),
            history: store
                .as_ref()
                .and_then(|s| s.list_history(200).ok())
                .unwrap_or_default(),
            downloads: store
                .as_ref()
                .and_then(|s| s.list_downloads(100).ok())
                .unwrap_or_default(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        };

        let (html, _title) = render_internal_page(&uri, &snapshot);
        let bytes = glib::Bytes::from_owned(html.into_bytes());
        let len = bytes.len() as i64;
        let stream = gio::MemoryInputStream::from_bytes(&bytes);
        request.finish(&stream, len, Some("text/html; charset=utf-8"));
    });
}

fn resolve_cli_urls(raw_urls: &[String], cfg: &BrowserConfig) -> Vec<String> {
    raw_urls
        .iter()
        .filter_map(|raw| {
            match resolve_omnibox_input(
                raw,
                cfg.default_search_engine,
                cfg.custom_search_template.as_deref(),
                false,
            ) {
                OmniboxResolution::Navigate(u) | OmniboxResolution::Internal(u) => Some(u),
                OmniboxResolution::Blocked { .. } => None,
            }
        })
        .collect()
}

fn spawn_or_route_window(
    app: &gtk4::Application,
    paths: &AppPaths,
    windows: &Rc<RefCell<Vec<Rc<BrowserWindow>>>>,
    opts: WindowLaunchOptions,
) {
    let target: Option<Rc<BrowserWindow>> = {
        let guard = windows.borrow();
        if opts.is_private {
            guard.iter().rev().find(|w| w.is_private()).cloned()
        } else if let Some(ref prof) = opts.profile_name {
            guard
                .iter()
                .rev()
                .find(|w| !w.is_private() && w.profile_name() == *prof)
                .cloned()
        } else {
            guard.iter().rev().find(|w| !w.is_private()).cloned()
        }
    };

    if let Some(existing) = target {
        if opts.initial_urls.is_empty() && !opts.is_private {
            // Explicit profile switch or dock re-activate focuses existing window cleanly
        } else if opts.initial_urls.is_empty() {
            existing.open_tab_uri("banyux://newtab/");
        } else {
            for u in &opts.initial_urls {
                existing.open_tab_uri(u);
            }
        }
        existing.gtk_window().present();
        return;
    }

    let app_clone = app.clone();
    let paths_clone = paths.clone();
    let windows_clone = windows.clone();
    let spawn_cb = Rc::new(move |child_opts: WindowLaunchOptions| {
        spawn_or_route_window(&app_clone, &paths_clone, &windows_clone, child_opts);
    });

    match BrowserWindow::build(app, paths.clone(), opts, spawn_cb) {
        Ok(bw) => {
            let ptr = Rc::as_ptr(&bw) as usize;
            let windows_destroy = windows.clone();
            bw.gtk_window().connect_destroy(move |_| {
                windows_destroy
                    .borrow_mut()
                    .retain(|item| (Rc::as_ptr(item) as usize) != ptr);
            });
            windows.borrow_mut().push(bw);
        }
        Err(err) => {
            eprintln!("Failed opening BANYUX window: {err}");
        }
    }
}

fn main() -> glib::ExitCode {
    let uid = unsafe { libc::geteuid() };
    if let Err(msg) = check_non_root_uid(uid) {
        eprintln!("{msg}");
        return glib::ExitCode::from(1);
    }

    let raw_args: Vec<String> = std::env::args().collect();
    let parsed_early = match parse_cli_args(&raw_args) {
        Ok(o) => o,
        Err(err) => {
            eprintln!("Argument error: {err}");
            return glib::ExitCode::from(2);
        }
    };

    let paths = AppPaths::resolve_default();
    if let Some(early) = parsed_early.early_exit {
        match early {
            EarlyExitAction::Help => print_help(),
            EarlyExitAction::Version => print_version(),
            EarlyExitAction::Doctor => print_doctor(&paths),
            EarlyExitAction::StatusJson => print_status_json(&paths),
        }
        return glib::ExitCode::SUCCESS;
    }

    if std::env::var_os("GSK_RENDERER").is_none() {
        unsafe {
            std::env::set_var("GSK_RENDERER", "cairo");
        }
    }
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // Software Cairo GSK rendering cannot zero-copy import WebKit DMA-BUF EGL textures
        // reliably across Mesa/Xvfb/hybrid GPUs; disabling DMA-BUF prevents blank viewports.
        unsafe {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
    glib::set_prgname(Some(APP_ID));
    glib::set_application_name(APP_NAME);

    let mut flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    if parsed_early.quit_after_ms.is_some()
        || std::env::var_os("BANYUX_RUST_BROWSER_NON_UNIQUE").as_deref()
            == Some(std::ffi::OsStr::new("1"))
    {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }

    let app = gtk4::Application::builder()
        .application_id(APP_ID)
        .flags(flags)
        .build();

    let paths_startup = paths.clone();
    app.connect_startup(move |_| {
        register_banyux_scheme(&paths_startup);
    });

    let windows: Rc<RefCell<Vec<Rc<BrowserWindow>>>> = Rc::new(RefCell::new(Vec::new()));
    let paths_cmd = paths;
    app.connect_command_line(move |app, cmdline| {
        let argv: Vec<String> = cmdline
            .arguments()
            .into_iter()
            .map(|os| os.to_string_lossy().to_string())
            .collect();
        let cli = match parse_cli_args(&argv) {
            Ok(o) => o,
            Err(err) => {
                eprintln!("Command-line error: {err}");
                return glib::ExitCode::from(2);
            }
        };

        let cfg = BrowserConfig::load_or_default(&paths_cmd.config_file);
        let resolved_urls = resolve_cli_urls(&cli.urls, &cfg);
        let opts = WindowLaunchOptions {
            initial_urls: resolved_urls,
            profile_name: cli.profile,
            is_private: cli.private,
            maximize: !cli.no_maximize,
        };

        spawn_or_route_window(app, &paths_cmd, &windows, opts);

        if let Some(ms) = cli.quit_after_ms {
            let app_quit = app.clone();
            glib::timeout_add_local_once(Duration::from_millis(ms), move || {
                app_quit.quit();
            });
        }
        glib::ExitCode::SUCCESS
    });

    app.run_with_args(&raw_args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags_and_rejects_root_uid() {
        assert!(check_non_root_uid(0).is_err());
        assert!(check_non_root_uid(1000).is_ok());

        let parsed = parse_cli_args([
            "banyux-rust-browser",
            "--private",
            "--no-maximize",
            "--profile",
            "work",
            "--quit-after-ms",
            "500",
            "https://example.org",
        ])
        .expect("parse args");
        assert!(parsed.private);
        assert!(parsed.no_maximize);
        assert_eq!(parsed.profile.as_deref(), Some("work"));
        assert_eq!(parsed.quit_after_ms, Some(500));
        assert_eq!(parsed.urls, vec!["https://example.org"]);

        assert!(parse_cli_args(["banyux-rust-browser", "--profile", "../bad"]).is_err());
        assert!(parse_cli_args(["banyux-rust-browser", "--unknown-flag"]).is_err());
    }
}
