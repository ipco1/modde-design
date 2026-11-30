//! Programs the release ships next to the app (`ffmpeg`, `ffprobe`, `ffplay`), found before the ones on `PATH`, so
//! a user who downloads a release doesn't have to install ffmpeg. This only builds a path; it starts nothing.

use std::path::PathBuf;

/// The program to run for `name`: the copy in the folder of the running executable when there is one (a release
/// zip), else `name` itself, which the OS looks up on `PATH`.
pub fn program(name: &str) -> PathBuf {
    let file_name = if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    let beside_exe = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join(&file_name)));
    match beside_exe {
        Some(path) if path.is_file() => path,
        _ => PathBuf::from(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_not_beside_the_executable_is_looked_up_on_the_path() {
        assert_eq!(program("surely-not-bundled"), PathBuf::from("surely-not-bundled"));
    }
}
