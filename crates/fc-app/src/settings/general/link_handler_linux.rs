//! Per-user ownership of the `fc:` link type on Linux (DR2.3.5): a desktop entry in the user's applications folder
//! and the default for `x-scheme-handler/fc` in the user's `mimeapps.list`. Only the Settings button writes them.
//!
//! The twin of the Windows registry row. The same safety applies: the entry carries an owner marker, and the
//! button only replaces or removes files and lines that carry it. A handler another program put there is shown
//! as "In use" and never touched.

use crate::app::FrankApp;
use crate::settings::rows;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{Id, Ui};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The file name of the desktop entry, in `$XDG_DATA_HOME/applications`.
const DESKTOP_ID: &str = "modde-link-handler.desktop";
/// The line that says the entry is Modde's. The whole value is compared before the entry is replaced or removed.
const OWNER_KEY: &str = "X-Modde-Handler-Owner";
const OWNER: &str = "modde.design";
/// The link type, as the desktop entry and `mimeapps.list` name it.
const LINK_TYPE: &str = "x-scheme-handler/fc";
const DEFAULTS_SECTION: &str = "[Default Applications]";
/// Longest `mimeapps.list` read. A real one is a few kilobytes.
const MAX_MIMEAPPS_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Registration {
    NotRegistered,
    Modde,
    AnotherApp,
}

/// The two folders the registration lives in.
struct Places {
    /// `$XDG_DATA_HOME/applications`
    applications: PathBuf,
    /// `$XDG_CONFIG_HOME/mimeapps.list`
    mimeapps: PathBuf,
}

impl Places {
    /// The user's folders by the XDG rules, or `None` when there is neither `XDG_*` nor `HOME`.
    fn of_this_user() -> Option<Places> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let from = |variable: &str, fallback: &str| {
            let set = std::env::var_os(variable).map(PathBuf::from).filter(|path| path.is_absolute());
            set.or_else(|| home.as_ref().map(|home| home.join(fallback)))
        };
        Some(Places {
            applications: from("XDG_DATA_HOME", ".local/share")?.join("applications"),
            mimeapps: from("XDG_CONFIG_HOME", ".config")?.join("mimeapps.list"),
        })
    }

    fn desktop_entry(&self) -> PathBuf {
        self.applications.join(DESKTOP_ID)
    }
}

pub(super) fn show(app: &mut FrankApp, ui: &mut Ui) {
    let id = Id::unique("modde-link-handler-status");
    let status = ui.data_mut(|data| data.get_temp_mut_or_insert_with(id, current_registration).clone());
    let label = match &status {
        Ok(Registration::NotRegistered) => "Enable",
        Ok(Registration::Modde) => "Disable",
        Ok(Registration::AnotherApp) => "In use",
        Err(_) => "Unavailable",
    };
    let description = match &status {
        Ok(Registration::AnotherApp) => "Another app already handles this link type.",
        Err(error) => error,
        _ => "Open board and item links from other apps on this device.",
    };
    let is_enabled = matches!(status, Ok(Registration::NotRegistered | Registration::Modde));
    rows::row(ui, "Open Modde links", description, |ui| {
        let response =
            ui.add_enabled_ui(is_enabled, |ui| widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, label));
        if response.inner.clicked() {
            let result = change(status == Ok(Registration::Modde));
            app.status = match result {
                Ok(()) if label == "Enable" => "Modde links enabled".to_owned(),
                Ok(()) => "Modde links disabled".to_owned(),
                Err(error) => format!("Could not change link registration: {error}"),
            };
            ui.data_mut(|data| data.remove::<Result<Registration, String>>(id));
        }
    });
}

fn current_registration() -> Result<Registration, String> {
    let places = Places::of_this_user().ok_or("There is no home folder to register the link type in")?;
    registration(&places).map_err(|error| error.to_string())
}

fn change(is_disabling: bool) -> io::Result<()> {
    let places = Places::of_this_user().ok_or_else(|| io::Error::other("There is no home folder"))?;
    let executable = std::env::current_exe()?;
    if is_disabling { disable(&places) } else { enable(&places, &executable) }
}

fn registration(places: &Places) -> io::Result<Registration> {
    let entry = read_text(&places.desktop_entry(), MAX_MIMEAPPS_BYTES)?;
    let is_ours = entry.as_deref().is_some_and(is_modde_entry);
    if entry.is_some() && !is_ours {
        return Ok(Registration::AnotherApp);
    }
    let mimeapps = read_text(&places.mimeapps, MAX_MIMEAPPS_BYTES)?.unwrap_or_default();
    match first_default(&mimeapps) {
        None => Ok(Registration::NotRegistered),
        Some(handler) if handler == DESKTOP_ID => {
            Ok(if is_ours { Registration::Modde } else { Registration::NotRegistered })
        }
        Some(_) => Ok(Registration::AnotherApp),
    }
}

fn enable(places: &Places, executable: &Path) -> io::Result<()> {
    if registration(places)? == Registration::AnotherApp {
        return Err(io::Error::other("The fc link type already has a handler"));
    }
    let entry = desktop_entry(executable).map_err(io::Error::other)?;
    std::fs::create_dir_all(&places.applications)?;
    write_atomically(&places.desktop_entry(), &entry)?;
    let mimeapps = read_text(&places.mimeapps, MAX_MIMEAPPS_BYTES)?.unwrap_or_default();
    if let Err(error) = write_atomically(&places.mimeapps, &with_default(&mimeapps)) {
        // The entry alone changes nothing for the system, but a half registration is not left behind.
        let _ = std::fs::remove_file(places.desktop_entry());
        return Err(error);
    }
    refresh_desktop_database(&places.applications);
    Ok(())
}

fn disable(places: &Places) -> io::Result<()> {
    if registration(places)? != Registration::Modde {
        return Err(io::Error::other("Modde does not own the fc link registration"));
    }
    let mimeapps = read_text(&places.mimeapps, MAX_MIMEAPPS_BYTES)?.unwrap_or_default();
    write_atomically(&places.mimeapps, &without_default(&mimeapps))?;
    std::fs::remove_file(places.desktop_entry())?;
    refresh_desktop_database(&places.applications);
    Ok(())
}

/// The desktop entry for the app at `executable`. Run with `--activate-link <link>`: the whole command line is the
/// flag and the link, which `fc_core::deep_link::read_args` reads and never takes for a project folder.
fn desktop_entry(executable: &Path) -> Result<String, String> {
    let executable = executable.to_str().ok_or("The executable path is not Unicode")?;
    if executable.chars().any(char::is_control) {
        return Err("The executable path has a control character".to_owned());
    }
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Modde link handler\n\
         Comment=Opens Modde board, item, page and search links\n\
         Exec={}\n\
         Terminal=false\n\
         NoDisplay=true\n\
         MimeType={LINK_TYPE};\n\
         {OWNER_KEY}={OWNER}\n",
        exec_command(executable)
    ))
}

/// Characters that make the Desktop Entry specification require quotes around an `Exec` argument.
const EXEC_RESERVED: &str = " \t\n\"'\\><~|&;$*?#()`";

/// The `Exec` value that runs `executable` on one link, with `%u` last for the launcher to replace by the link.
///
/// A path without reserved characters is written as it is: `xdg-open` outside the big desktops reads the first word
/// of `Exec` literally and can't start a quoted path. A path with them is quoted as the specification says: inside
/// the quotes `"`, `` ` ``, `$` and `\` get a backslash, and the string escape then doubles each backslash. `%` is
/// doubled in both forms so it is no field code.
fn exec_command(executable: &str) -> String {
    let needs_quotes = executable.chars().any(|character| EXEC_RESERVED.contains(character));
    let mut path = String::new();
    for character in executable.chars() {
        match character {
            '%' => path.push_str("%%"),
            '\\' => path.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                path.push_str(r"\\");
                path.push(character);
            }
            other => path.push(other),
        }
    }
    if needs_quotes {
        path = format!("\"{path}\"");
    }
    format!("{path} {} %u", fc_core::deep_link::ACTIVATE_FLAG)
}

/// Whether `entry` is a desktop entry this button wrote: its owner line, compared whole.
fn is_modde_entry(entry: &str) -> bool {
    entry.lines().any(|line| line == format!("{OWNER_KEY}={OWNER}"))
}

/// The first desktop file `mimeapps.list` names as the default for the `fc` link type.
fn first_default(mimeapps: &str) -> Option<&str> {
    let mut is_in_defaults = false;
    for line in mimeapps.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            is_in_defaults = line == DEFAULTS_SECTION;
        } else if is_in_defaults && let Some(handlers) = default_line_handlers(line) {
            return handlers.split(';').map(str::trim).find(|handler| !handler.is_empty());
        }
    }
    None
}

/// The handlers of a `x-scheme-handler/fc=a.desktop;b.desktop;` line, or `None` for any other line.
fn default_line_handlers(line: &str) -> Option<&str> {
    let (key, handlers) = line.split_once('=')?;
    (key.trim() == LINK_TYPE).then_some(handlers)
}

/// `mimeapps.list` with Modde as the default for the link type. Everything else in the file stays as it was.
fn with_default(mimeapps: &str) -> String {
    let own_line = format!("{LINK_TYPE}={DESKTOP_ID};");
    let mut lines: Vec<String> = Vec::new();
    let mut is_in_defaults = false;
    let mut has_section = false;
    let mut is_written = false;
    for line in mimeapps.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if is_in_defaults && !is_written {
                push_before_trailing_blanks(&mut lines, own_line.clone());
                is_written = true;
            }
            is_in_defaults = trimmed == DEFAULTS_SECTION;
            has_section |= is_in_defaults;
        } else if is_in_defaults && default_line_handlers(trimmed).is_some() {
            // The first line replaces the link type's default; Modde was checked to own it or nobody did.
            if !is_written {
                lines.push(own_line.clone());
                is_written = true;
            }
            continue;
        }
        lines.push(line.to_owned());
    }
    if !is_written {
        if has_section {
            push_before_trailing_blanks(&mut lines, own_line);
        } else {
            lines.push(DEFAULTS_SECTION.to_owned());
            lines.push(own_line);
        }
    }
    lines.join("\n") + "\n"
}

/// Adds `line` after the last line with text, so a blank line that separates sections keeps separating them.
fn push_before_trailing_blanks(lines: &mut Vec<String>, line: String) {
    let blanks = lines.iter().rev().take_while(|existing| existing.trim().is_empty()).count();
    lines.insert(lines.len() - blanks, line);
}

/// `mimeapps.list` without Modde's entry for the link type. Handlers of other apps on the same line stay, and so does
/// every other line.
fn without_default(mimeapps: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut is_in_defaults = false;
    for line in mimeapps.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            is_in_defaults = trimmed == DEFAULTS_SECTION;
        } else if is_in_defaults && let Some(handlers) = default_line_handlers(trimmed) {
            let others: Vec<&str> =
                handlers.split(';').map(str::trim).filter(|handler| !handler.is_empty() && *handler != DESKTOP_ID).collect();
            if !others.is_empty() {
                lines.push(format!("{LINK_TYPE}={};", others.join(";")));
            }
            continue;
        }
        lines.push(line.to_owned());
    }
    if lines.is_empty() { String::new() } else { lines.join("\n") + "\n" }
}

/// The text of `path`, `None` when the file is not there. A file past `max_bytes` is an error, not a truncation.
fn read_text(path: &Path, max_bytes: u64) -> io::Result<Option<String>> {
    use std::io::Read;
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut text = String::new();
    file.take(max_bytes + 1).read_to_string(&mut text)?;
    if text.len() as u64 > max_bytes {
        return Err(io::Error::other(format!("{} is too large", path.display())));
    }
    Ok(Some(text))
}

/// Writes `text` next to `path` and renames it over, so a crash never leaves half a file.
fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::other("no folder"))?;
    std::fs::create_dir_all(folder)?;
    let temporary = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path).inspect_err(|_| {
        // The rename failed, so the temporary file is still ours to remove.
        let _ = std::fs::remove_file(&temporary);
    })
}

/// Lets desktops that read `mimeinfo.cache` (GNOME, KDE) see the entry now. Optional: without the program the entry
/// is found at the next login.
fn refresh_desktop_database(applications: &Path) {
    let started = Command::new("update-desktop-database")
        .arg(applications)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut child) = started {
        // ponytail: waited for on the UI thread, a few milliseconds for one folder; move to a worker if it grows.
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(tag: &str) -> Places {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        let root = std::env::temp_dir().join(format!("fc-handler-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        Places { applications: root.join("share/applications"), mimeapps: root.join("config/mimeapps.list") }
    }

    fn forget(places: &Places) {
        let root = places.mimeapps.parent().unwrap().parent().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    const EXECUTABLE: &str = "/opt/Modde Design/frankencanvas";

    #[test]
    fn the_entry_runs_the_app_on_one_quoted_link_and_carries_the_owner_line() {
        let entry = desktop_entry(Path::new(EXECUTABLE)).unwrap();
        assert!(entry.contains("Exec=\"/opt/Modde Design/frankencanvas\" --activate-link %u\n"), "{entry}");
        let plain = desktop_entry(Path::new("/opt/modde/frankencanvas")).unwrap();
        assert!(plain.contains("Exec=/opt/modde/frankencanvas --activate-link %u\n"), "no quotes when none are needed");
        assert!(entry.contains("MimeType=x-scheme-handler/fc;\n"));
        assert!(entry.contains("NoDisplay=true\n"));
        assert!(is_modde_entry(&entry));
    }

    #[test]
    fn a_path_with_characters_the_launcher_reads_is_escaped_the_way_the_specification_says() {
        assert_eq!(exec_command(r"/a b/$HOME/`x`/50%/q\u"), r#""/a b/\\$HOME/\\`x\\`/50%%/q\\\\u" --activate-link %u"#);
        assert_eq!(exec_command("/a\"b"), r#""/a\\"b" --activate-link %u"#);
        assert!(desktop_entry(Path::new("/a\nExec=evil")).is_err(), "a line break would add a key to the entry");
    }

    #[test]
    fn only_a_whole_owner_line_marks_an_entry_as_modde() {
        assert!(!is_modde_entry("[Desktop Entry]\nX-Modde-Handler-Owner=modde.design.evil\n"));
        assert!(!is_modde_entry("[Desktop Entry]\n# X-Modde-Handler-Owner=modde.design\n"));
        assert!(!is_modde_entry("[Desktop Entry]\nName=Another\n"));
    }

    #[test]
    fn enabling_writes_the_entry_and_the_default_and_disabling_removes_only_those() {
        let places = places("cycle");
        std::fs::create_dir_all(places.mimeapps.parent().unwrap()).unwrap();
        let before = "[Default Applications]\nx-scheme-handler/http=firefox.desktop;\n\n[Added Associations]\nx-scheme-handler/fc=kept.desktop;\n";
        std::fs::write(&places.mimeapps, before).unwrap();
        assert_eq!(registration(&places).unwrap(), Registration::NotRegistered);

        enable(&places, Path::new(EXECUTABLE)).unwrap();
        assert_eq!(registration(&places).unwrap(), Registration::Modde);
        let written = std::fs::read_to_string(&places.mimeapps).unwrap();
        assert!(written.contains("x-scheme-handler/http=firefox.desktop;"));
        assert!(written.contains("firefox.desktop;\nx-scheme-handler/fc=modde-link-handler.desktop;\n\n[Added"), "{written}");
        assert!(written.contains("[Added Associations]\nx-scheme-handler/fc=kept.desktop;"), "other sections stay");

        disable(&places).unwrap();
        assert_eq!(registration(&places).unwrap(), Registration::NotRegistered);
        assert!(!places.desktop_entry().exists());
        let restored = std::fs::read_to_string(&places.mimeapps).unwrap();
        assert!(!restored.contains("modde-link-handler"));
        assert!(restored.contains("x-scheme-handler/http=firefox.desktop;"));
        assert!(restored.contains("[Added Associations]\nx-scheme-handler/fc=kept.desktop;"));
        forget(&places);
    }

    #[test]
    fn a_handler_another_app_set_is_in_use_and_neither_enable_nor_disable_touches_it() {
        let places = places("another");
        std::fs::create_dir_all(places.mimeapps.parent().unwrap()).unwrap();
        let theirs = "[Default Applications]\nx-scheme-handler/fc=other.desktop;\n";
        std::fs::write(&places.mimeapps, theirs).unwrap();
        assert_eq!(registration(&places).unwrap(), Registration::AnotherApp);
        assert!(enable(&places, Path::new(EXECUTABLE)).is_err());
        assert!(disable(&places).is_err());
        assert_eq!(std::fs::read_to_string(&places.mimeapps).unwrap(), theirs);
        assert!(!places.desktop_entry().exists());
        forget(&places);
    }

    #[test]
    fn an_entry_of_our_name_without_the_owner_line_is_never_replaced_or_deleted() {
        let places = places("foreign-entry");
        std::fs::create_dir_all(&places.applications).unwrap();
        let theirs = "[Desktop Entry]\nName=Somebody else's\nExec=other %u\n";
        std::fs::write(places.desktop_entry(), theirs).unwrap();
        assert_eq!(registration(&places).unwrap(), Registration::AnotherApp);
        assert!(enable(&places, Path::new(EXECUTABLE)).is_err());
        assert!(disable(&places).is_err());
        assert_eq!(std::fs::read_to_string(places.desktop_entry()).unwrap(), theirs);
        forget(&places);
    }

    #[test]
    fn disabling_keeps_other_apps_on_the_same_line_and_an_empty_default_goes_away() {
        let mixed = "[Default Applications]\nx-scheme-handler/fc=modde-link-handler.desktop;second.desktop;\n";
        assert_eq!(without_default(mixed), "[Default Applications]\nx-scheme-handler/fc=second.desktop;\n");
        let only = "[Default Applications]\nx-scheme-handler/fc=modde-link-handler.desktop;\n";
        assert_eq!(without_default(only), "[Default Applications]\n");
        assert_eq!(without_default(""), "");
    }

    #[test]
    fn a_stale_default_without_our_entry_is_not_a_registration_and_enable_repairs_it() {
        let places = places("stale");
        std::fs::create_dir_all(places.mimeapps.parent().unwrap()).unwrap();
        std::fs::write(&places.mimeapps, "[Default Applications]\nx-scheme-handler/fc=modde-link-handler.desktop;\n").unwrap();
        assert_eq!(registration(&places).unwrap(), Registration::NotRegistered);
        enable(&places, Path::new(EXECUTABLE)).unwrap();
        assert_eq!(registration(&places).unwrap(), Registration::Modde);
        forget(&places);
    }

    #[test]
    fn a_mimeapps_file_without_a_defaults_section_gets_one() {
        assert_eq!(with_default(""), "[Default Applications]\nx-scheme-handler/fc=modde-link-handler.desktop;\n");
        let only_added = "[Added Associations]\na/b=c.desktop;\n";
        let written = with_default(only_added);
        assert!(written.starts_with(only_added));
        assert!(written.ends_with("[Default Applications]\nx-scheme-handler/fc=modde-link-handler.desktop;\n"));
    }

    #[test]
    fn a_huge_or_broken_mimeapps_file_is_an_error_and_never_a_panic() {
        let places = places("huge");
        std::fs::create_dir_all(places.mimeapps.parent().unwrap()).unwrap();
        std::fs::write(&places.mimeapps, vec![b'a'; MAX_MIMEAPPS_BYTES as usize + 1]).unwrap();
        assert!(registration(&places).is_err());
        std::fs::write(&places.mimeapps, [0xff, 0xfe, b'\n']).unwrap();
        assert!(registration(&places).is_err(), "text that isn't UTF-8 is refused");
        forget(&places);
    }
}
