/// Extract the executable path from a registry Run command line.
///
/// Rules (deterministic, documented limitation):
/// - If the string starts with a quote, return the contents of the first
///   quoted span (this is the exe even when it contains spaces).
/// - Otherwise return the first whitespace-delimited token.
/// - Whitespace-only input returns None.
pub fn exe_from_command(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"')?;
        let path = rest[..end].trim();
        if path.is_empty() {
            return None;
        }
        return Some(path.to_string());
    }
    s.split_whitespace().next().map(|t| t.to_string())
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
                Some(val) => out.push_str(&val),
                None => {
                    out.push('%');
                    out.push_str(name);
                    out.push('%');
                }
            }
            rest = &after[end + 1..];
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
}
