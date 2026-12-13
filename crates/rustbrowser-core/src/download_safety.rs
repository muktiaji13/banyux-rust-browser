// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mukutist

use std::ffi::CString;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "sh", "appimage", "deb", "run", "bin", "exe", "py", "pl", "rb", "msi", "jar", "bat",
];

/// Returns true when the sanitized filename carries an executable or installer extension.
pub fn is_executable_filename(name: &str) -> bool {
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    EXECUTABLE_EXTENSIONS.contains(&lower.as_str())
}

fn truncate_utf8_bytes(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = 0;
    for (idx, ch) in input.char_indices() {
        let next = idx + ch.len_utf8();
        if next > max_bytes {
            break;
        }
        end = next;
    }
    &input[..end]
}

/// Sanitizes an untrusted server/URL filename down to a safe single-segment basename.
pub fn sanitize_download_filename(suggested_name: &str) -> String {
    let normalized = suggested_name.replace('\\', "/");
    let segment = normalized
        .rsplit('/')
        .find(|s| !s.trim().is_empty())
        .unwrap_or("download.bin");

    let cleaned: String = segment
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\' && *c != '\0')
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');

    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return "download.bin".to_string();
    }

    if trimmed.len() <= 180 {
        return trimmed.to_string();
    }

    if let Some((stem, ext)) = trimmed.rsplit_once('.') {
        if ext.len() <= 16 {
            let max_stem = 180usize.saturating_sub(ext.len() + 1);
            let short_stem = truncate_utf8_bytes(stem, max_stem);
            if !short_stem.is_empty() {
                return format!("{short_stem}.{ext}");
            }
        }
    }
    let fallback = truncate_utf8_bytes(trimmed, 180);
    if fallback.is_empty() {
        "download.bin".to_string()
    } else {
        fallback.to_string()
    }
}

fn verify_real_directory_no_symlink(dir: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(dir).map_err(|e| {
        format!(
            "download directory '{}' is inaccessible: {e}",
            dir.display()
        )
    })?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "download directory '{}' cannot be a symbolic link",
            dir.display()
        ));
    }
    if !meta.file_type().is_dir() {
        return Err(format!(
            "download target '{}' is not a directory",
            dir.display()
        ));
    }

    let c_path = CString::new(dir.as_os_str().as_bytes())
        .map_err(|_| "download directory path contains interior null byte".to_string())?;
    // SAFETY: `c_path` is NUL-terminated; O_NOFOLLOW | O_DIRECTORY verifies kernel-side
    // without following a final symlink race, then closes immediately.
    let fd = unsafe {
        libc::open(
            c_path.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
        )
    };
    if fd < 0 {
        let err = std::io::Error::last_os_error();
        return Err(format!(
            "cannot safely open download directory '{}': {err}",
            dir.display()
        ));
    }
    unsafe {
        libc::close(fd);
    }
    Ok(())
}

/// Resolves a collision-free, traversal-safe download destination inside `dir`
/// and returns `(unique_dest_path, is_executable)`.
pub fn resolve_safe_download_path(
    dir: &Path,
    suggested_name: &str,
) -> Result<(PathBuf, bool), String> {
    verify_real_directory_no_symlink(dir)?;

    let safe_name = sanitize_download_filename(suggested_name);
    let is_exec = is_executable_filename(&safe_name);
    let (stem, ext) = match safe_name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), Some(e.to_string())),
        _ => (safe_name.clone(), None),
    };

    for index in 0..=9999u32 {
        let candidate_name = if index == 0 {
            safe_name.clone()
        } else if let Some(ref ext) = ext {
            format!("{stem} ({index}).{ext}")
        } else {
            format!("{stem} ({index})")
        };
        let candidate = dir.join(&candidate_name);
        match fs::symlink_metadata(&candidate) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok((candidate, is_exec)),
            Ok(_) => continue,
            Err(e) => {
                return Err(format!(
                    "failed checking candidate path '{}': {e}",
                    candidate.display()
                ))
            }
        }
    }

    Err("too many filename collisions in download directory".to_string())
}
