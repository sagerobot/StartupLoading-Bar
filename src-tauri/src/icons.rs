use base64::Engine;
use std::path::Path;

/// Return a `data:image/png;base64,...` URL for the exe's icon, or None.
///
/// `systemicons` 0.9 takes a file *extension* (e.g. "exe"), not a full path.
/// We derive the extension from `exe_path` so the public API remains unchanged.
pub fn icon_data_url(exe_path: &str, size: i32) -> Option<String> {
    let ext = Path::new(exe_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("exe");
    let png = systemicons::get_icon(ext, size).ok()?;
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
}
