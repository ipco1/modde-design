//! Registering the `fc://` scheme with the operating system (DR2.3.5), so a click on a Modde link in a browser, a
//! chat or another document opens this app. Settings > General has the button; nothing is registered unless the user
//! asks, and the user can remove it again. It never needs administrator rights:
//!
//! - **Windows:** keys under `HKEY_CURRENT_USER\Software\Classes\fc` (the per-user part of the registry), written
//!   with the `reg.exe` that ships with Windows. Removing deletes the same keys, and only when they point at this
//!   app.
//! - **Linux:** a desktop entry `~/.local/share/applications/modde-design.desktop` with
//!   `MimeType=x-scheme-handler/fc;`, made the default handler with `xdg-mime`. Removing deletes the entry.
//! - **macOS:** an app can't register a scheme at run time. The `.app` bundle declares it in its `Info.plist`, under
//!   `CFBundleURLTypes` with `CFBundleURLSchemes` set to `fc` (nothing to do here, and the button says so).
//!
//! The commands are built by plain functions ([`windows_commands`], [`desktop_entry`]) so tests check them on every
//! system; only running them depends on the system we are on.

use eframe::egui;
use fc_core::deep_link::LINK_FLAG;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// The scheme, without `://`.
pub const SCHEME: &str = "fc";
/// Name of the Linux desktop entry.
const DESKTOP_FILE: &str = "modde-design.desktop";
/// The scheme's key under the user's registry classes.
const WINDOWS_KEY: &str = r"HKCU\Software\Classes\fc";
/// What Windows lists the scheme as.
const FRIENDLY_NAME: &str = "URL:Modde Design";
/// Windows flag that keeps `reg.exe` from flashing a console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Whether `fc://` links open this app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemeState {
    /// This app is the handler.
    Registered,
    /// Nobody, or another program, is.
    NotRegistered,
    /// This system registers it another way (macOS: the app bundle) or can't be asked.
    NotAvailable,
}

/// The command Windows runs for a link: the exe, then `--link` and the link as one quoted argument. `--link` makes
/// the app use that value alone, so an extra argument a careless launcher adds can't name a project folder.
fn windows_open_command(exe: &Path) -> String {
    format!("\"{}\" {LINK_FLAG} \"%1\"", exe.display())
}

/// Which `reg.exe` calls register the scheme for `exe`. Each inner list is one call's arguments.
pub fn windows_commands(root_key: &str, exe: &Path) -> Vec<Vec<String>> {
    let exe_text = exe.display();
    let key = |sub: &str| format!("{root_key}{sub}");
    let add = |sub: &str, name_args: &[&str], data: String| -> Vec<String> {
        let mut args = vec!["add".to_owned(), key(sub)];
        args.extend(name_args.iter().map(|arg| (*arg).to_owned()));
        args.extend(["/d".to_owned(), data, "/f".to_owned()]);
        args
    };
    vec![
        add("", &["/ve"], FRIENDLY_NAME.to_owned()),
        add("", &["/v", "URL Protocol"], String::new()),
        add(r"\DefaultIcon", &["/ve"], format!("\"{exe_text}\",0")),
        add(r"\shell\open\command", &["/ve"], windows_open_command(exe)),
    ]
}

/// The Linux desktop entry for `exe`: it opens `%u` (the link) and lists the scheme as one it handles. A path with
/// a line break can't be written in a one-line `Exec` value, so it is refused.
pub fn desktop_entry(exe: &Path) -> Result<String, String> {
    let exe = exe.display().to_string();
    if exe.chars().any(char::is_control) {
        return Err("the app's path has a control character, so a desktop entry can't name it".to_owned());
    }
    // The Exec value is quoted, and a literal `%` or `"` or `\` or `$` or backtick in the path is escaped. The file
    // format reads backslashes once more before the quoting rule does, so a literal backslash takes four.
    let path: String = exe
        .chars()
        .flat_map(|character| match character {
            '%' => vec!['%', '%'],
            '\\' => vec!['\\'; 4],
            '"' | '`' | '$' => vec!['\\', character],
            other => vec![other],
        })
        .collect();
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Modde Design\nComment=Opens Modde links\nExec=\"{path}\" %u\n\
         Terminal=false\nNoDisplay=true\nMimeType=x-scheme-handler/{SCHEME};\n"
    ))
}

/// Makes this app the handler of `fc://` for the user. The message says what was done.
pub fn register(exe: &Path) -> Result<String, String> {
    if cfg!(windows) {
        for args in windows_commands(WINDOWS_KEY, exe) {
            run_reg(&args)?;
        }
        return Ok("Modde links now open this app".to_owned());
    }
    if cfg!(target_os = "macos") {
        return Err(macos_note());
    }
    register_linux(exe)
}

/// Removes the registration, if it is this app's. The message says what was done.
pub fn unregister(exe: &Path) -> Result<String, String> {
    if cfg!(target_os = "macos") {
        return Err(macos_note());
    }
    if state(exe) != SchemeState::Registered {
        return Ok("Modde links were not registered to this app".to_owned());
    }
    if cfg!(windows) {
        run_reg(&windows_delete(WINDOWS_KEY))?;
    } else {
        let file = desktop_file().ok_or("this computer has no home folder for the desktop entry")?;
        std::fs::remove_file(&file).map_err(|error| format!("could not remove {}: {error}", file.display()))?;
    }
    Ok("Modde links no longer open this app".to_owned())
}

/// Whether `fc://` opens `exe` now. Asks the system, so call it off the UI thread.
pub fn state(exe: &Path) -> SchemeState {
    if cfg!(target_os = "macos") {
        return SchemeState::NotAvailable;
    }
    if cfg!(windows) {
        return windows_state(WINDOWS_KEY, exe);
    }
    linux_state()
}

fn macos_note() -> String {
    "macOS registers the fc:// scheme from the app bundle: its Info.plist lists fc under CFBundleURLTypes".to_owned()
}

/// The `reg.exe` call that removes the scheme's whole key.
fn windows_delete(root_key: &str) -> Vec<String> {
    vec!["delete".to_owned(), root_key.to_owned(), "/f".to_owned()]
}

fn windows_state(root_key: &str, exe: &Path) -> SchemeState {
    let command_key = format!(r"{root_key}\shell\open\command");
    let Ok(output) = reg_command(&["query".to_owned(), command_key, "/ve".to_owned()]).output() else {
        return SchemeState::NotAvailable;
    };
    let listing = String::from_utf8_lossy(&output.stdout);
    let is_set_by_us = default_value(&listing).is_some_and(|value| value == windows_open_command(exe));
    if output.status.success() && is_set_by_us { SchemeState::Registered } else { SchemeState::NotRegistered }
}

/// The data of the `(Default)` value in `reg query <key> /ve` output, whole. Another program's command that merely
/// contains our path (`...\modde.exe.bak`) is a different value and must not count as ours.
fn default_value(listing: &str) -> Option<&str> {
    listing.lines().find_map(|line| {
        let (_, data) = line.split_once("REG_SZ").or_else(|| line.split_once("REG_EXPAND_SZ"))?;
        Some(data.trim())
    })
}

fn linux_state() -> SchemeState {
    let Ok(output) = Command::new("xdg-mime").args(["query", "default", &format!("x-scheme-handler/{SCHEME}")]).output()
    else {
        return SchemeState::NotAvailable;
    };
    let handler = String::from_utf8_lossy(&output.stdout);
    if handler.trim() == DESKTOP_FILE { SchemeState::Registered } else { SchemeState::NotRegistered }
}

fn register_linux(exe: &Path) -> Result<String, String> {
    let file = desktop_file().ok_or("this computer has no home folder for the desktop entry")?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|error| format!("could not make {}: {error}", folder.display()))?;
    }
    let entry = desktop_entry(exe)?;
    std::fs::write(&file, entry).map_err(|error| format!("could not write {}: {error}", file.display()))?;
    let default = Command::new("xdg-mime")
        .args(["default", DESKTOP_FILE, &format!("x-scheme-handler/{SCHEME}")])
        .status()
        .map_err(|error| format!("could not run xdg-mime: {error}"))?;
    if !default.success() {
        return Err("xdg-mime could not make Modde the handler of fc:// links".to_owned());
    }
    // The menu cache is only a speed-up; the handler works without it.
    let _ = Command::new("update-desktop-database").arg(file.parent().unwrap_or(Path::new("."))).status();
    Ok("Modde links now open this app".to_owned())
}

/// `$XDG_DATA_HOME/applications/<desktop file>`, or `~/.local/share/applications/<desktop file>`.
fn desktop_file() -> Option<PathBuf> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(data_home.join("applications").join(DESKTOP_FILE))
}

fn run_reg(args: &[String]) -> Result<(), String> {
    let output = reg_command(args).output().map_err(|error| format!("could not run reg.exe: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    Err(format!("reg.exe refused: {}", detail.trim()))
}

/// `reg.exe` with `args`, without a console window. Off Windows it is a command that fails to start.
fn reg_command(args: &[String]) -> Command {
    let mut command = Command::new("reg");
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// What the worker answers: the state after the change, and what the change said (nothing for a look).
type Answer = (SchemeState, Option<Result<String, String>>);

/// What Settings > General shows about the registration, and the work behind its button. `reg.exe`, `xdg-mime` and the
/// file system run on a worker thread, so the Settings window never waits for them.
#[derive(Debug, Default)]
pub struct SchemeUi {
    state: Option<SchemeState>,
    /// The answer of the thread started by the last click or the first look: the new state and a message.
    job: Option<Receiver<Answer>>,
    /// What the last click did, or why it failed.
    message: Option<Result<String, String>>,
}

impl SchemeUi {
    /// Starts the first look at the system, and picks up a finished one. Call once per frame while Settings shows.
    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.state.is_none() && self.job.is_none() {
            self.start(ctx, Change::Look);
        }
        let Some(job) = &self.job else { return };
        match job.try_recv() {
            Ok((state, message)) => {
                self.state = Some(state);
                self.message = message.or(self.message.take());
                self.job = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            Err(TryRecvError::Disconnected) => {
                self.state = Some(SchemeState::NotAvailable);
                self.job = None;
            }
        }
    }

    /// The row's description under its title.
    pub fn description(&self) -> String {
        match (&self.message, self.state) {
            (Some(Err(reason)), _) => reason.clone(),
            (Some(Ok(done)), _) => done.clone(),
            (None, None) => "Checking this computer\u{2026}".to_owned(),
            (None, Some(SchemeState::Registered)) => "Links that start with fc:// open this app.".to_owned(),
            (None, Some(SchemeState::NotRegistered)) => "Make links that start with fc:// open this app.".to_owned(),
            (None, Some(SchemeState::NotAvailable)) => macos_note(),
        }
    }

    /// The button's label, or None when there is nothing to click (still looking, or the system does it itself).
    pub fn button_label(&self) -> Option<&'static str> {
        if self.job.is_some() {
            return None;
        }
        match self.state? {
            SchemeState::Registered => Some("Remove"),
            SchemeState::NotRegistered => Some("Register"),
            SchemeState::NotAvailable => None,
        }
    }

    /// Registers, or removes the registration when it is there.
    pub fn toggle(&mut self, ctx: &egui::Context) {
        let change = if self.state == Some(SchemeState::Registered) { Change::Remove } else { Change::Register };
        self.message = None;
        self.start(ctx, change);
    }

    fn start(&mut self, ctx: &egui::Context, change: Change) {
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("fc-scheme".into()).spawn(move || {
            let exe = std::env::current_exe().map_err(|error| format!("could not find this app: {error}"));
            let message = match (&exe, change) {
                (Err(reason), _) => Some(Err(reason.clone())),
                (Ok(exe), Change::Register) => Some(register(exe)),
                (Ok(exe), Change::Remove) => Some(unregister(exe)),
                (Ok(_), Change::Look) => None,
            };
            let state = exe.map_or(SchemeState::NotAvailable, |exe| state(&exe));
            // The window may have closed; nobody is left to read the answer.
            let _ = sender.send((state, message));
            ctx.request_repaint();
        });
        match spawned {
            Ok(_) => self.job = Some(receiver),
            Err(error) => self.message = Some(Err(format!("could not start the check: {error}"))),
        }
    }
}

#[derive(Clone, Copy)]
enum Change {
    Look,
    Register,
    Remove,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_calls_write_only_under_the_current_users_classes_and_point_at_the_exe() {
        let exe = Path::new(r"C:\Program Files\Modde\modde.exe");
        let commands = windows_commands(WINDOWS_KEY, exe);
        assert_eq!(commands.len(), 4);
        for args in &commands {
            assert_eq!(args[0], "add");
            assert!(args[1].starts_with(r"HKCU\Software\Classes\fc"), "{args:?}: no admin-only key");
            assert_eq!(args.last().map(String::as_str), Some("/f"));
        }
        let open = commands.iter().find(|args| args[1].ends_with(r"shell\open\command")).unwrap();
        assert!(open.contains(&r#""C:\Program Files\Modde\modde.exe" --link "%1""#.to_owned()));
        assert!(commands.iter().any(|args| args.contains(&"URL Protocol".to_owned())), "marks it as a URL scheme");
    }

    #[test]
    fn only_the_whole_registered_command_counts_as_ours() {
        let exe = Path::new(r"C:\Program Files\Modde\modde.exe");
        let listing = |data: &str| {
            format!("\r\nHKEY_CURRENT_USER\\Software\\Classes\\fc\\shell\\open\\command\r\n    (Default)    REG_SZ    {data}\r\n")
        };
        let ours = windows_open_command(exe);
        assert_eq!(default_value(&listing(&ours)), Some(ours.as_str()));
        let backup = format!("{} --link \"%1\"", r#""C:\Program Files\Modde\modde.exe.bak""#);
        assert_ne!(default_value(&listing(&backup)), Some(ours.as_str()), "a .bak program is another handler");
        let other = r#""C:\Other\player.exe" "C:\Program Files\Modde\modde.exe" "%1""#;
        assert_ne!(default_value(&listing(other)), Some(ours.as_str()), "mentioning our path is not owning it");
        assert_eq!(default_value("ERROR: The system was unable to find the specified registry key or value."), None);
    }

    #[test]
    fn the_desktop_entry_handles_the_scheme_and_quotes_an_exe_path_with_spaces_and_percent_signs() {
        let entry = desktop_entry(Path::new("/opt/My Apps/100%/modde")).unwrap();
        assert!(entry.contains("MimeType=x-scheme-handler/fc;"));
        assert!(entry.contains("Exec=\"/opt/My Apps/100%%/modde\" %u"), "{entry}");
        assert!(entry.starts_with("[Desktop Entry]\n"));
    }

    #[test]
    fn a_path_with_a_quote_or_dollar_sign_cannot_break_out_of_the_exec_line() {
        let entry = desktop_entry(Path::new("/tmp/a\"b$c")).unwrap();
        assert!(entry.contains(r#"Exec="/tmp/a\"b\$c" %u"#), "{entry}");
    }

    #[test]
    fn a_literal_backslash_takes_four_in_the_exec_line_and_a_line_break_is_refused() {
        let entry = desktop_entry(Path::new(r"C:\apps\modde")).unwrap();
        assert!(entry.contains(r#"Exec="C:\\\\apps\\\\modde" %u"#), "{entry}");
        assert!(desktop_entry(Path::new("/tmp/a\nExec=/bin/evil")).is_err());
        assert!(desktop_entry(Path::new("/tmp/a\rb")).is_err());
    }

    #[test]
    fn the_row_says_what_it_is_doing_and_offers_the_button_that_fits_the_state() {
        let mut ui = SchemeUi::default();
        assert!(ui.description().starts_with("Checking"));
        assert_eq!(ui.button_label(), None, "no button until the system answered");
        ui.state = Some(SchemeState::NotRegistered);
        assert_eq!(ui.button_label(), Some("Register"));
        ui.state = Some(SchemeState::Registered);
        assert_eq!(ui.button_label(), Some("Remove"));
        ui.state = Some(SchemeState::NotAvailable);
        assert_eq!(ui.button_label(), None);
        assert!(ui.description().contains("Info.plist"));
        ui.message = Some(Err("reg.exe refused: access denied".to_owned()));
        assert!(ui.description().contains("refused"), "a failure is shown instead of the usual text");
    }

    /// Runs the real `reg.exe` against a throwaway key (never the real `fc` one), then removes it.
    #[test]
    fn on_windows_the_registry_calls_register_report_and_remove_a_scheme_for_the_current_user() {
        if !cfg!(windows) {
            return;
        }
        let key = format!(r"HKCU\Software\Classes\fc-test-{}", std::process::id());
        let exe = Path::new(r"C:\Program Files\Modde Test\modde.exe");
        assert_eq!(windows_state(&key, exe), SchemeState::NotRegistered);
        for args in windows_commands(&key, exe) {
            run_reg(&args).expect("reg.exe accepts the call without administrator rights");
        }
        assert_eq!(windows_state(&key, exe), SchemeState::Registered);
        let elsewhere = Path::new(r"C:\Other\app.exe");
        assert_eq!(windows_state(&key, elsewhere), SchemeState::NotRegistered, "only this app counts as the handler");
        let backup = Path::new(r"C:\Program Files\Modde Test\modde.exe.bak");
        assert_eq!(windows_state(&key, backup), SchemeState::NotRegistered, "a longer path is another program");
        run_reg(&windows_delete(&key)).expect("the key is removed");
        assert_eq!(windows_state(&key, exe), SchemeState::NotRegistered);
    }

    #[test]
    fn the_scheme_is_fc() {
        assert_eq!(SCHEME, "fc");
        assert!(WINDOWS_KEY.ends_with(SCHEME));
    }
}
