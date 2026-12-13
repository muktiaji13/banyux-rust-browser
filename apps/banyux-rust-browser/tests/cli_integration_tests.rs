// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use std::process::Command;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_banyux-rust-browser")
}

#[test]
fn cli_help_version_doctor_and_status_json_work_without_display() {
    let help = Command::new(bin_path())
        .arg("--help")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("run --help");
    assert!(help.status.success());
    let help_out = String::from_utf8_lossy(&help.stdout);
    assert!(help_out.contains("BANYUX Rust Browser"));
    assert!(help_out.contains("--private"));
    assert!(help_out.contains("--profile"));
    assert!(help_out.contains("--status-json"));
    assert!(!help_out.contains('\u{2014}'));

    let ver = Command::new(bin_path())
        .arg("--version")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("run --version");
    assert!(ver.status.success());
    let ver_out = String::from_utf8_lossy(&ver.stdout);
    assert!(ver_out.contains("banyux-rust-browser"));

    let tmp = tempfile::tempdir().expect("tempdir");
    let status = Command::new(bin_path())
        .arg("--status-json")
        .env("HOME", tmp.path())
        .env("XDG_CONFIG_HOME", tmp.path().join("cfg"))
        .env("XDG_DATA_HOME", tmp.path().join("data"))
        .env("XDG_CACHE_HOME", tmp.path().join("cache"))
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("run --status-json");
    assert!(status.status.success());
    let parsed: serde_json::Value =
        serde_json::from_slice(&status.stdout).expect("valid status JSON");
    assert_eq!(
        parsed.get("app_id").and_then(|v| v.as_str()),
        Some("org.banyux.RustBrowser")
    );
    assert!(parsed.get("profiles").is_some());

    let doctor = Command::new(bin_path())
        .arg("--doctor")
        .env("HOME", tmp.path())
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("run --doctor");
    assert!(doctor.status.success());
    let doc_out = String::from_utf8_lossy(&doctor.stdout);
    assert!(doc_out.contains("config_ok: true"));
}

#[test]
fn cli_gui_launch_renders_and_exits_with_quit_after_ms() {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let tmp = tempfile::tempdir().expect("tempdir");
    let out = Command::new(bin_path())
        .args([
            "--no-maximize",
            "--quit-after-ms",
            "800",
            "--profile",
            "testprof",
            "banyux://newtab/",
        ])
        .env("HOME", tmp.path())
        .env("XDG_CONFIG_HOME", tmp.path().join("cfg"))
        .env("XDG_DATA_HOME", tmp.path().join("data"))
        .env("XDG_CACHE_HOME", tmp.path().join("cache"))
        .output()
        .expect("run GUI launch");
    assert!(
        out.status.success(),
        "GUI launch failed: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}
