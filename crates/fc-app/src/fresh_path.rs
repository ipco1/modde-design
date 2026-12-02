//! Windows: picks up programs installed after the shell that launched the app was opened.
//!
//! Media plays through `ffmpeg`, `ffplay` and `ffprobe`, and PDFs render through `pdftoppm`, all found on `PATH`.
//! Installers (winget, the MSI installers) write the new folder to the user or machine `Path` in the registry, but a
//! process only sees the `PATH` it was started with. So `cargo run` from an open terminal would still say
//! "ffplay not found" after installing FFmpeg. At startup we add the registry entries the process is missing.

/// Adds the folders from the registry's user and machine `Path` that this process's `PATH` lacks.
/// Call it first thing in `main`, before any thread starts (it sets an environment variable).
#[cfg(windows)]
pub fn refresh() {
    let current = std::env::var("PATH").unwrap_or_default();
    let mut dirs: Vec<String> = current.split(';').filter(|d| !d.is_empty()).map(str::to_owned).collect();
    let before = dirs.len();
    for key in ["HKCU\\Environment", "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment"] {
        for dir in registry_path(key).split(';').filter(|d| !d.is_empty()) {
            let dir = expand_vars(dir);
            if !dirs.iter().any(|d| d.eq_ignore_ascii_case(&dir)) {
                dirs.push(dir);
            }
        }
    }
    if dirs.len() != before {
        // SAFETY: called at the top of `main`, before any other thread exists, so nothing reads the environment
        // while it changes.
        unsafe { std::env::set_var("PATH", dirs.join(";")) };
    }
}

#[cfg(not(windows))]
pub fn refresh() {}

/// The `Path` value under a registry key, read with `reg query` (no registry crate). Empty when missing.
#[cfg(windows)]
fn registry_path(key: &str) -> String {
    let Ok(output) = std::process::Command::new("reg").args(["query", key, "/v", "Path"]).output() else {
        return String::new();
    };
    parse_reg_value(&String::from_utf8_lossy(&output.stdout)).unwrap_or_default()
}

/// The data of the `Path` line in `reg query` output: `    Path    REG_EXPAND_SZ    C:\a;C:\b`.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_reg_value(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix("Path")?.trim_start();
        let (kind, data) = rest.split_once(char::is_whitespace)?;
        kind.starts_with("REG_").then(|| data.trim().to_owned())
    })
}

/// Expands `%NAME%` from the environment, as Windows does for `REG_EXPAND_SZ`. Unknown names stay as written.
#[cfg_attr(not(windows), allow(dead_code))]
fn expand_vars(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let Some(len) = rest[start + 1..].find('%') else { break };
        let name = &rest[start + 1..start + 1 + len];
        out.push_str(&rest[..start]);
        match std::env::var(name) {
            Ok(value) if !name.is_empty() => out.push_str(&value),
            _ => out.push_str(&rest[start..start + len + 2]),
        }
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_path_line_of_reg_query() {
        let output = "\r\nHKEY_CURRENT_USER\\Environment\r\n    Path    REG_EXPAND_SZ    C:\\a;%X%\\b\r\n\r\n";
        assert_eq!(parse_reg_value(output).as_deref(), Some("C:\\a;%X%\\b"));
        assert_eq!(parse_reg_value("ERROR: not found"), None);
    }

    #[test]
    fn expands_known_variables_and_keeps_unknown_ones() {
        let path = std::env::var("PATH").expect("PATH is set");
        assert_eq!(expand_vars("%PATH%\\bin"), format!("{path}\\bin"));
        assert_eq!(expand_vars("%FC_SURELY_UNSET_VAR%\\x"), "%FC_SURELY_UNSET_VAR%\\x");
        assert_eq!(expand_vars("no vars; 50% off"), "no vars; 50% off");
    }
}
