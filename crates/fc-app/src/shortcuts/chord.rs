//! One key combination ("chord") as people write it: `Ctrl+Shift+D`, `Alt+Up`, `F9`, `Shift+/`. This is the form
//! `prefs.json` and `prefs_set` use, and what Settings › Keyboard shortcuts draws as key caps.
//!
//! Ctrl stands for the platform's command key (egui's `Modifiers::COMMAND`), so a set written on Linux or Windows
//! reads as Cmd on a Mac. Modifiers are written Ctrl, Alt, Shift in that order, as After Effects writes them.

use eframe::egui::{Key, KeyboardShortcut, Modifiers};

/// The longest chord text accepted from outside (`prefs.json`, `prefs_set`): "Ctrl+Alt+Shift+BrowserFavorites"
/// is 31 characters.
const MAX_CHORD_CHARS: usize = 40;

/// The modifiers as a chord stores them: Ctrl and Cmd are both the command key, so a press on any platform
/// compares equal to the chord it was recorded as.
// ponytail: a Mac's Control key folds into Cmd here; keep them apart when the Mac build gets its own set (MO27.1.11).
pub fn normalized(modifiers: Modifiers) -> Modifiers {
    Modifiers {
        alt: modifiers.alt,
        ctrl: false,
        shift: modifiers.shift,
        mac_cmd: false,
        command: modifiers.command || modifiers.ctrl || modifiers.mac_cmd,
    }
}

/// `chord` with its modifiers [`normalized`], for comparing.
pub fn normalized_chord(chord: KeyboardShortcut) -> KeyboardShortcut {
    KeyboardShortcut::new(normalized(chord.modifiers), chord.logical_key)
}

/// Reads `Ctrl+Shift+D` (modifiers in any order and case; `Cmd`, `Control` and `Option` are accepted too). The key
/// is any name egui knows (`D`, `Up`, `F9`, `/`, `Slash`, `+`).
pub fn parse(text: &str) -> Result<KeyboardShortcut, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("a shortcut needs a key".to_owned());
    }
    if text.chars().count() > MAX_CHORD_CHARS {
        return Err(format!("a shortcut is at most {MAX_CHORD_CHARS} characters"));
    }
    // The plus key itself: "+" alone, or a chord that ends in "++".
    let (modifier_text, key_name) = if text == "+" {
        ("", "+")
    } else if let Some(modifiers) = text.strip_suffix("++") {
        (modifiers, "+")
    } else {
        text.rsplit_once('+').unwrap_or(("", text))
    };
    let mut modifiers = Modifiers::NONE;
    for part in modifier_text.split('+').map(str::trim).filter(|part| !part.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" | "command" => modifiers.command = true,
            "shift" => modifiers.shift = true,
            "alt" | "option" => modifiers.alt = true,
            _ => return Err(format!("\"{part}\" is not a modifier (Ctrl, Alt or Shift) in \"{text}\"")),
        }
    }
    let key_name = key_name.trim();
    let Some(key) = Key::from_name(key_name) else {
        return Err(format!("\"{key_name}\" is not a key in \"{text}\""));
    };
    if is_modifier_key(key) {
        return Err(format!("\"{text}\" needs a key that is not a modifier"));
    }
    Ok(KeyboardShortcut::new(modifiers, key))
}

/// The text [`parse`] reads back: `Ctrl+Alt+Shift+Up`.
pub fn label(chord: &KeyboardShortcut) -> String {
    let mut parts = modifier_names(chord.modifiers);
    parts.push(key_text(chord.logical_key));
    parts.join("+")
}

/// The key caps the row draws: `["Ctrl", "Shift", "↑"]`.
pub fn caps(chord: &KeyboardShortcut) -> Vec<&'static str> {
    let mut caps = modifier_names(chord.modifiers);
    let key = match chord.logical_key {
        Key::ArrowUp => "↑",
        Key::ArrowDown => "↓",
        Key::ArrowLeft => "←",
        Key::ArrowRight => "→",
        other => key_text(other),
    };
    caps.push(key);
    caps
}

/// Why the operating system keeps `chord` for itself, if it does (MO27.1.7). Such keys never reach the app on every
/// system, so they can't be given to a shortcut; Esc is refused apart, by every caller, because it cancels.
// ponytail: the list is the Windows and Linux desktop's; macOS' own keys (Cmd+Q, Cmd+H, Cmd+Tab) join it when the Mac
// set exists (MO27.1.11). The Windows key is a modifier egui doesn't report, so it can't be recorded anyway.
pub fn reserved_reason(chord: &KeyboardShortcut) -> Option<&'static str> {
    let chord = normalized_chord(*chord);
    let modifiers = chord.modifiers;
    let (is_ctrl, is_alt, is_shift) = (modifiers.command, modifiers.alt, modifiers.shift);
    match chord.logical_key {
        Key::F4 if is_alt && !is_ctrl && !is_shift => Some("closes the window"),
        Key::Tab if is_alt && !is_ctrl => Some("switches between windows"),
        Key::Delete if is_ctrl && is_alt && !is_shift => Some("opens the system's security screen"),
        Key::Space if is_alt && !is_ctrl && !is_shift => Some("opens the window's system menu"),
        Key::Escape if is_ctrl => Some("opens the system's start menu or task manager"),
        key if is_ctrl && is_alt && !is_shift && is_function_key(key) => Some("switches to another console"),
        _ => None,
    }
}

/// F1 to F12, the keys Ctrl+Alt turns into console switches on Linux.
fn is_function_key(key: Key) -> bool {
    matches!(
        key,
        Key::F1
            | Key::F2
            | Key::F3
            | Key::F4
            | Key::F5
            | Key::F6
            | Key::F7
            | Key::F8
            | Key::F9
            | Key::F10
            | Key::F11
            | Key::F12
    )
}

/// Whether `key` only modifies other keys (a press of Shift alone is not a shortcut).
pub fn is_modifier_key(key: Key) -> bool {
    matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::SuperLeft
            | Key::SuperRight
            | Key::CapsLock
            | Key::NumLock
            | Key::Fn
    )
}

fn modifier_names(modifiers: Modifiers) -> Vec<&'static str> {
    let modifiers = normalized(modifiers);
    let mut names = Vec::new();
    if modifiers.command {
        names.push("Ctrl");
    }
    if modifiers.alt {
        names.push("Alt");
    }
    if modifiers.shift {
        names.push("Shift");
    }
    names
}

/// A key as a chord writes it: its symbol for punctuation (`/`, `[`), its name otherwise (`Up`, `F9`, `Space`).
fn key_text(key: Key) -> &'static str {
    match key {
        Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight => key.name(),
        // egui's symbol for minus is U+2212; people type the ASCII one.
        Key::Minus => "-",
        _ => key.symbol_or_name(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chord_reads_back_as_it_is_written() {
        let texts =
            ["Ctrl+Shift+D", "Alt+Up", "F9", "Shift+/", "Ctrl++", "Ctrl+-", "Ctrl+Alt+Shift+PageDown", "?", "+"];
        for text in texts {
            assert_eq!(label(&parse(text).unwrap()), text);
        }
    }

    #[test]
    fn modifiers_are_read_in_any_order_and_case() {
        let chord = parse(" shift + cmd + d ").unwrap();
        assert_eq!(label(&chord), "Ctrl+Shift+D");
        assert_eq!(parse("Option+Left").unwrap(), parse("Alt+Left").unwrap());
    }

    #[test]
    fn a_ctrl_press_on_linux_matches_the_ctrl_chord() {
        let pressed = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        assert_eq!(normalized(pressed), parse("Ctrl+A").unwrap().modifiers);
    }

    #[test]
    fn bad_chords_are_refused_with_a_reason_and_never_panic() {
        let long = "Ctrl+".repeat(20);
        let texts =
            ["", "Ctrl+Shift+", "Ctrl+", "Hyper+D", "Ctrl+Nope", "Shift+ShiftLeft", "é", "Ctrl+é", long.as_str()];
        for text in texts {
            assert!(parse(text).is_err(), "{text:?} was accepted");
        }
    }

    #[test]
    fn the_keys_the_system_keeps_are_reserved_with_a_reason() {
        for text in ["Alt+F4", "Alt+Tab", "Ctrl+Alt+Delete", "Alt+Space", "Ctrl+Alt+F2", "Ctrl+Shift+Esc"] {
            assert!(reserved_reason(&parse(text).unwrap()).is_some(), "{text} is free");
        }
        for text in ["F4", "Ctrl+F4", "Alt+Shift+F4", "Ctrl+Alt+Shift+F2", "Alt+D", "Ctrl+Alt+'", "Shift+Tab"] {
            assert_eq!(reserved_reason(&parse(text).unwrap()), None, "{text} is reserved");
        }
    }

    #[test]
    fn caps_draw_arrows_as_arrows() {
        assert_eq!(caps(&parse("Alt+Up").unwrap()), ["Alt", "↑"]);
        assert_eq!(caps(&parse("Ctrl+Alt+P").unwrap()), ["Ctrl", "Alt", "P"]);
    }
}
