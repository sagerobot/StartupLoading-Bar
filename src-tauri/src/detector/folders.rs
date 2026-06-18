use std::fs;
use std::path::{Path, PathBuf};

use crate::detector::cmdline::expand_env;
use crate::detector::naming::{display_name, stable_id};
use crate::detector::types::{ExpectedApp, StartupSource};

/// Per-user and common (all-users) startup folders.
fn startup_dirs() -> Vec<(PathBuf, bool)> {
    let mut dirs = Vec::new();
    let appdata = expand_env(r"%AppData%\Microsoft\Windows\Start Menu\Programs\Startup");
    dirs.push((PathBuf::from(appdata), false));
    let common = expand_env(r"%ProgramData%\Microsoft\Windows\Start Menu\Programs\Startup");
    dirs.push((PathBuf::from(common), true));
    dirs
}

/// Resolve a startup-folder entry to a target exe path, if it is one.
/// `.lnk` shortcuts are parsed; `.exe` files are used directly; anything
/// else is ignored.
fn resolve_entry(path: &Path) -> Option<String> {
    let ext = path.extension().and_then(|e| e.to_str())?.to_lowercase();
    match ext.as_str() {
        "exe" => Some(path.to_string_lossy().to_string()),
        "lnk" => resolve_lnk(path),
        _ => None,
    }
}

/// Parse a `.lnk` and return its target path if available.
///
/// API notes for lnk 0.5.1:
/// - `ShellLink::open` returns `Result<ShellLink, lnk::Error>`
/// - `link.link_info()` returns `&Option<LinkInfo>`
/// - `info.local_base_path()` returns `&Option<String>`
/// - `info.local_base_path_unicode()` returns `&Option<String>`
/// - `link.relative_path()` returns `&Option<String>`
fn resolve_lnk(path: &Path) -> Option<String> {
    let link = lnk::ShellLink::open(path).ok()?;

    // Prefer the Unicode local base path (most reliable on modern Windows),
    // then the ANSI local base path, then fall back to the relative path
    // stored in the .lnk string data section.
    if let Some(info) = link.link_info().as_ref() {
        if let Some(p) = info.local_base_path_unicode() {
            if !p.is_empty() {
                return Some(p.clone());
            }
        }
        if let Some(p) = info.local_base_path() {
            if !p.is_empty() {
                return Some(p.clone());
            }
        }
    }

    // relative_path() returns &Option<String>; clone to obtain Option<String>.
    link.relative_path().clone()
}

pub fn read_startup_folders() -> Vec<ExpectedApp> {
    let mut out = Vec::new();
    for (dir, common) in startup_dirs() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(exe) = resolve_entry(&p) {
                if !exe.to_lowercase().ends_with(".exe") {
                    continue;
                }
                out.push(ExpectedApp {
                    id: stable_id(&exe),
                    name: display_name(&exe),
                    exe_path: exe,
                    source: StartupSource::StartupFolder { common },
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_startup_folders_returns_wellformed() {
        let apps = read_startup_folders();
        for a in &apps {
            assert!(!a.id.is_empty());
            assert!(a.exe_path.to_lowercase().ends_with(".exe"));
        }
    }
}
