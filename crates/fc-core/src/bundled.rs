//! Programs the release ships next to the app (`ffmpeg`, `ffprobe`, `ffplay`), found before the ones on `PATH`, so
//! a user who downloads a release doesn't have to install ffmpeg. [`command`] and [`hidden`] build the commands the
//! app starts: on Windows a console program started from a window app opens a console window of its own unless it
//! is told not to, so every helper the app runs (ffmpeg on each video frame and playback, ffprobe, ffplay, pdftoppm,
//! `reg`) goes through [`hidden`]. They start nothing themselves.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

/// Windows' `CREATE_NO_WINDOW` process flag: the child gets no console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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

/// A command for the bundled helper `name` (see [`program`]) that never opens a console window.
pub fn command(name: &str) -> Command {
    hidden(program(name))
}

/// A command for `program` that never opens a console window on Windows (elsewhere a plain `Command`). Every helper
/// program the app starts is built with it: owner, 2026-12-03, "each playback spawns a cmd window".
pub fn hidden(program: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_not_beside_the_executable_is_looked_up_on_the_path() {
        assert_eq!(program("surely-not-bundled"), PathBuf::from("surely-not-bundled"));
    }
}
