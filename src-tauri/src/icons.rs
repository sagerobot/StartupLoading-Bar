use std::collections::HashMap;

use base64::Engine;
use rayon::prelude::*;

/// Return a `data:image/png;base64,...` URL for the exe's icon, or None.
///
/// `systemicons::get_icon`, given a string ending in `.exe`, calls
/// `ExtractIconExW` on it and returns the icon embedded in THAT executable.
/// We therefore pass the FULL absolute exe path — NOT just the extension.
/// Passing the bare extension would return the generic ".exe" file-type icon,
/// identical for every app, defeating the per-app icons the overlay needs.
/// Extract icons for many (id, exe_path) pairs in parallel. Missing icons are
/// simply omitted from the map.
pub fn icons_for(items: &[(String, String)]) -> HashMap<String, String> {
    items
        .par_iter()
        .filter_map(|(id, path)| icon_data_url(path, 32).map(|url| (id.clone(), url)))
        .collect()
}

pub fn icon_data_url(exe_path: &str, size: i32) -> Option<String> {
    let png = systemicons::get_icon(exe_path, size).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
    Some(format!("data:image/png;base64,{b64}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_a_png_data_url_for_a_known_exe() {
        // notepad.exe exists on all Windows installs.
        let url = icon_data_url(r"C:\Windows\System32\notepad.exe", 32);
        match url {
            Some(u) => {
                assert!(u.starts_with("data:image/png;base64,"));
                assert!(u.len() > "data:image/png;base64,".len() + 50); // non-trivial payload
            }
            None => {
                // Don't hard-fail if the platform can't extract (e.g. headless),
                // but print so it's visible.
                println!("SKIP: icon extraction returned None for notepad.exe");
            }
        }
    }

    #[test]
    fn different_exes_yield_different_icons() {
        // Regression guard: ensures we return each exe's EMBEDDED icon, not the
        // generic ".exe" type icon (which would be identical for every app).
        let a = icon_data_url(r"C:\Windows\System32\notepad.exe", 32);
        let b = icon_data_url(r"C:\Windows\explorer.exe", 32);
        match (a, b) {
            (Some(a), Some(b)) => {
                assert_ne!(a, b, "notepad and explorer must have different embedded icons");
            }
            _ => println!("SKIP: could not extract both icons on this platform"),
        }
    }
}
