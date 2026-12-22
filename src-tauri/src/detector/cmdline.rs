/// Extract the executable path from a registry Run command line.
///
/// Rules (deterministic, documented limitations):
/// - If the string starts with a quote, return the contents of the first
///   quoted span (this is the exe even when it contains spaces).
/// - Otherwise, if the string contains a `.exe` boundary (case-insensitive,
///   followed by end-of-string or a non-alphanumeric char), return everything
///   up to and including that boundary (handles unquoted paths with spaces,
///   e.g. "Program Files" installs).
/// - Otherwise, return the first whitespace-delimited token.
/// - Whitespace-only input returns None.
pub fn exe_from_command(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('"') {
        // Windows tolerates a missing closing quote: the path runs to the end.
        let end = rest.find('"').unwrap_or(rest.len());
        let path = rest[..end].trim();
        if path.is_empty() {
            return None;
        }
        return Some(path.to_string());
    }
    // Unquoted: prefer the path up to the first `.exe` boundary (handles
    // unquoted paths containing spaces, e.g. Program Files installs);
    // otherwise fall back to the first whitespace-delimited token.
    if let Some(end) = exe_boundary_end(s) {
        return Some(s[..end].to_string());
    }
    s.split_whitespace().next().map(|t| t.to_string())
}

/// Extract the target named by a Squirrel launcher's `--processStart` /
/// `--processStartAndWait` argument (also accepts `=value` and `/processStart`
/// forms, case-insensitive). Squirrel apps (Discord, Slack, GitHub Desktop)
/// autostart as `Update.exe --processStart App.exe`; the argument names the real
/// app. Returns the bare file name of the target, or None if not a Squirrel
/// launch command.
pub fn process_start_target(command: &str) -> Option<String> {
    let tokens = split_args(command);
    for (i, tok) in tokens.iter().enumerate() {
        let lower = tok.to_lowercase();
        let lower = lower.trim_start_matches(['-', '/']);
        if !lower.starts_with("processstart") {
            continue;
        }
        // value after '=' in the same token, otherwise the next token
        let raw_value = match tok.split_once('=') {
            Some((_, v)) => Some(v.to_string()),
            None => tokens.get(i + 1).map(|s| s.to_string()),
        };
        let value = raw_value?;
        let value = value.trim().trim_matches('"').trim();
        if value.is_empty() {
            return None;
        }
        let name = std::path::Path::new(value)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(value);
        return Some(name.to_string());
    }
    None
}

/// Split a command line on whitespace, keeping quoted spans together (the quotes
/// stay in the token).
fn split_args(command: &str) -> Vec<&str> {
    let mut quoted = false;
    command
        .split(|c: char| {
            if c == '"' {
                quoted = !quoted;
            }
            !quoted && c.is_whitespace()
        })
        .filter(|t| !t.is_empty())
        .collect()
}

/// Returns true if the path string points to a `.exe`
/// (case-insensitive, trailing whitespace tolerated).
pub fn path_is_exe(path: &str) -> bool {
    path.to_lowercase().trim_end().ends_with(".exe")
}

/// Byte index just past the first `.exe` token boundary (case-insensitive),
/// where the char after `.exe` is end-of-string or non-alphanumeric.
/// Returns None if no such boundary exists.
fn exe_boundary_end(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    while i + 4 <= b.len() {
        if b[i] == b'.'
            && b[i + 1].eq_ignore_ascii_case(&b'e')
            && b[i + 2].eq_ignore_ascii_case(&b'x')
            && b[i + 3].eq_ignore_ascii_case(&b'e')
        {
            let end = i + 4;
            let after_is_boundary = b.get(end).map_or(true, |c| !c.is_ascii_alphanumeric());
            if after_is_boundary {
                return Some(end);
            }
        }
        i += 1;
    }
    None
}

/// Expand `%VAR%` sequences using the provided lookup. Unknown vars are left
/// verbatim. Pure and fully testable.
pub fn expand_env_with<F>(input: &str, lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            match lookup(name) {
                Some(val) => {
                    out.push_str(&val);
                    rest = &after[end + 1..];
                }
                None => {
                    // Keep it verbatim, but let the closing `%` open the next
                    // variable (e.g. `100%\%NAME%`), as Windows does.
                    out.push('%');
                    out.push_str(name);
                    rest = &after[end..];
                }
            }
        } else {
            out.push('%');
            out.push_str(after);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

/// Convenience wrapper using the real process environment.
pub fn expand_env(input: &str) -> String {
    expand_env_with(input, |k| std::env::var(k).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_quoted_path_ignoring_args() {
        assert_eq!(
            exe_from_command(r#""C:\Program Files\App\app.exe" --minimized"#),
            Some(r"C:\Program Files\App\app.exe".to_string())
        );
    }

    #[test]
    fn extracts_unquoted_path_without_args() {
        assert_eq!(
            exe_from_command(r"C:\Tools\thing.exe"),
            Some(r"C:\Tools\thing.exe".to_string())
        );
    }

    #[test]
    fn extracts_unquoted_path_taking_first_token() {
        assert_eq!(
            exe_from_command(r"C:\Tools\thing.exe /silent"),
            Some(r"C:\Tools\thing.exe".to_string())
        );
    }

    #[test]
    fn empty_command_yields_none() {
        assert_eq!(exe_from_command("   "), None);
    }

    #[test]
    fn expands_known_env_var() {
        let lookup = |k: &str| match k {
            "ProgramFiles" => Some(r"C:\Program Files".to_string()),
            _ => None,
        };
        assert_eq!(
            expand_env_with(r"%ProgramFiles%\App\app.exe", lookup),
            r"C:\Program Files\App\app.exe"
        );
    }

    #[test]
    fn leaves_unknown_env_var_untouched() {
        let lookup = |_: &str| None;
        assert_eq!(expand_env_with("%NOPE%\\x.exe", lookup), "%NOPE%\\x.exe");
    }

    #[test]
    fn stray_percent_does_not_swallow_the_next_env_var() {
        let lookup = |k: &str| (k == "APP").then(|| "Foo".to_string());
        assert_eq!(expand_env_with(r"C:\100%\%APP%\x.exe", lookup), r"C:\100%\Foo\x.exe");
    }

    #[test]
    fn unterminated_quote_takes_the_rest_as_the_path() {
        assert_eq!(
            exe_from_command(r#""C:\Program Files\App\app.exe"#),
            Some(r"C:\Program Files\App\app.exe".to_string())
        );
    }

    #[test]
    fn recovers_unquoted_path_with_spaces_via_exe_boundary() {
        assert_eq!(
            exe_from_command(r"C:\Program Files (x86)\GOG Galaxy\GalaxyClient.exe /launchViaAutoStart"),
            Some(r"C:\Program Files (x86)\GOG Galaxy\GalaxyClient.exe".to_string())
        );
    }

    #[test]
    fn unquoted_without_exe_falls_back_to_first_token() {
        assert_eq!(
            exe_from_command(r"C:\Tools\runner --flag here"),
            Some(r"C:\Tools\runner".to_string())
        );
    }

    #[test]
    fn does_not_match_exe_inside_a_longer_extension() {
        // ".exec" must NOT be treated as ".exe" + boundary; fall back to first token.
        assert_eq!(
            exe_from_command(r"C:\weird\thing.exec stuff"),
            Some(r"C:\weird\thing.exec".to_string())
        );
    }

    #[test]
    fn process_start_target_extracts_squirrel_target() {
        assert_eq!(
            process_start_target(r#""C:\Users\u\AppData\Local\Discord\Update.exe" --processStart Discord.exe"#),
            Some("Discord.exe".to_string())
        );
    }

    #[test]
    fn process_start_target_handles_equals_and_and_wait_and_case() {
        assert_eq!(
            process_start_target(r"Update.exe --ProcessStart=Foo.exe"),
            Some("Foo.exe".to_string())
        );
        assert_eq!(
            process_start_target(r"Update.exe --processStartAndWait Bar.exe"),
            Some("Bar.exe".to_string())
        );
    }

    #[test]
    fn process_start_target_strips_any_path_to_file_name() {
        assert_eq!(
            process_start_target(r#"Update.exe --processStart "sub\App.exe""#),
            Some("App.exe".to_string())
        );
    }

    #[test]
    fn process_start_target_keeps_quoted_names_with_spaces() {
        let cmd = r#""C:\Users\Jo Doe\AppData\Local\MyApp\Update.exe" --processStart "My App.exe" --process-start-args "--min""#;
        assert_eq!(process_start_target(cmd), Some("My App.exe".to_string()));
        assert_eq!(
            process_start_target(r#"Update.exe --processStart="My App.exe""#),
            Some("My App.exe".to_string())
        );
    }

    #[test]
    fn process_start_target_none_when_absent() {
        assert_eq!(process_start_target(r#""C:\App\app.exe" --minimized"#), None);
    }

    #[test]
    fn path_is_exe_is_case_insensitive_and_trims() {
        assert!(path_is_exe(r"C:\a\Foo.EXE"));
        assert!(path_is_exe("c:\\a\\bar.exe   "));
        assert!(!path_is_exe(r"C:\a\note.txt"));
        assert!(!path_is_exe(""));
    }
}
