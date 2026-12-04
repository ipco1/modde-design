//! One key combination ("chord") as people write it: `Ctrl+Shift+D`, `Alt+Up`, `F9`, `Shift+/`. This is the form
//! `prefs.json` and `prefs_set` use, and what Settings › Keyboard shortcuts draws as key caps.
//!
//! Ctrl stands for the platform's command key (egui's `Modifiers::COMMAND`), so a set written on Linux or Windows
//! reads as Cmd on a Mac. Modifiers are written Ctrl, Alt, Shift in that order, as After Effects writes them.

use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use fc_core::remote::KeyboardLayout;

/// The longest chord text accepted from outside (`prefs.json`, `prefs_set`): "Ctrl+Alt+Shift+BrowserFavorites"
/// is 31 characters.
const MAX_CHORD_CHARS: usize = 40;

/// Which computer's key names the labels use (MO27.1.11): the same set reads Ctrl and Alt on a PC and Cmd and Option
/// on a Mac, as After Effects does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Pc,
    Mac,
}

impl Platform {
    /// The computer the app runs on.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") { Platform::Mac } else { Platform::Pc }
    }
}

/// The modifiers as a chord stores them: Ctrl and Cmd are both the command key, so a press on any platform
/// compares equal to the chord it was recorded as.
pub fn normalized(modifiers: Modifiers) -> Modifiers {
    normalized_for(modifiers, Platform::current())
}

/// [`normalized`] on `platform`. On a Mac egui already reports Cmd as the command key and keeps the Control key
/// apart, so it must not fold into Cmd there (Control+K is not Cmd+K); on a PC Ctrl is the command key.
pub fn normalized_for(modifiers: Modifiers, platform: Platform) -> Modifiers {
    let folds_ctrl = platform == Platform::Pc && modifiers.ctrl;
    Modifiers {
        alt: modifiers.alt,
        ctrl: false,
        shift: modifiers.shift,
        mac_cmd: false,
        command: modifiers.command || modifiers.mac_cmd || folds_ctrl,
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

/// One way to fire a shortcut: a key combination, or the same one pressed twice in a row (MO27.1.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub chord: KeyboardShortcut,
    /// Two quick presses of `chord` ("U U", After Effects' UU).
    pub is_double: bool,
}

/// Reads a [`Press`]: a chord (`Ctrl+K`), or the same chord twice with a space between (`U U`, `Ctrl+K Ctrl+K`).
pub fn parse_press(text: &str) -> Result<Press, String> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if let [first, second] = tokens[..]
        && let (Ok(first_chord), Ok(second_chord)) = (parse(first), parse(second))
    {
        if normalized_chord(first_chord) != normalized_chord(second_chord) {
            return Err(format!("\"{}\": a double press is the same key twice", text.trim()));
        }
        return Ok(Press { chord: first_chord, is_double: true });
    }
    parse(text).map(|chord| Press { chord, is_double: false })
}

/// The text [`parse_press`] reads back: `Ctrl+K`, or `U U` for a double press.
pub fn press_label(press: &Press) -> String {
    let label = label(&press.chord);
    if press.is_double { format!("{label} {label}") } else { label }
}

/// The text [`parse`] reads back: `Ctrl+Alt+Shift+Up`.
pub fn label(chord: &KeyboardShortcut) -> String {
    let mut parts = modifier_names(chord.modifiers);
    parts.push(key_text(chord.logical_key));
    parts.join("+")
}

/// How keys are named for the person reading: the computer's modifier names and, for a physical layout, the
/// characters that layout prints on the keys (MO27.1.10, MO27.1.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub platform: Platform,
    pub layout: KeyboardLayout,
}

impl Look {
    pub fn of(prefs: &crate::prefs::Prefs) -> Self {
        Look { platform: Platform::current(), layout: prefs.keyboard_layout }
    }

    pub fn current() -> Self {
        crate::prefs::with(Look::of)
    }
}

/// `chord` as a menu or tooltip writes it: `Ctrl+Shift+D` on a PC, `⌥⇧⌘D` on a Mac.
pub fn display_label(chord: &KeyboardShortcut, look: Look) -> String {
    let caps = display_caps(chord, look);
    match look.platform {
        Platform::Pc => caps.join("+"),
        Platform::Mac => caps.concat(),
    }
}

/// The key caps the row draws: `["Ctrl", "Shift", "↑"]` on a PC, `["⇧", "⌘", "↑"]` on a Mac. A physical layout
/// draws the key with its own character (the US `;` is `ñ` on a Spanish keyboard).
pub fn display_caps(chord: &KeyboardShortcut, look: Look) -> Vec<&'static str> {
    let modifiers = normalized(chord.modifiers);
    let mut caps = Vec::new();
    match look.platform {
        Platform::Pc => {
            if modifiers.command {
                caps.push("Ctrl");
            }
            if modifiers.alt {
                caps.push("Alt");
            }
            if modifiers.shift {
                caps.push("Shift");
            }
        }
        Platform::Mac => {
            if modifiers.alt {
                caps.push("⌥");
            }
            if modifiers.shift {
                caps.push("⇧");
            }
            if modifiers.command {
                caps.push("⌘");
            }
        }
    }
    caps.push(key_cap(chord.logical_key, look.layout));
    caps
}

/// One key as its cap shows it: arrows as arrows, and on a Spanish or Latin American layout the punctuation keys
/// as that keyboard prints them. The US key a chord names is the one at that position.
// ponytail: the Spanish (ISO) and Latin American unshifted characters are written from the standard layouts, and a
// custom or dead-key variant may differ; the matching never depends on them, only the drawing.
pub fn key_cap(key: Key, layout: KeyboardLayout) -> &'static str {
    let (spanish, latam) = match key {
        Key::Backtick => ("º", "|"),
        Key::Equals => ("¡", "¿"),
        Key::Minus => ("'", "'"),
        Key::OpenBracket => ("`", "´"),
        Key::CloseBracket => ("+", "+"),
        Key::Semicolon => ("ñ", "ñ"),
        Key::Quote => ("´", "{"),
        Key::Backslash => ("ç", "}"),
        Key::Slash => ("-", "-"),
        _ => return arrow_or_text(key),
    };
    match layout {
        KeyboardLayout::PhysicalSpanish => spanish,
        KeyboardLayout::PhysicalLatam => latam,
        KeyboardLayout::System | KeyboardLayout::PhysicalUs => arrow_or_text(key),
    }
}

fn arrow_or_text(key: Key) -> &'static str {
    match key {
        Key::ArrowUp => "↑",
        Key::ArrowDown => "↓",
        Key::ArrowLeft => "←",
        Key::ArrowRight => "→",
        // egui has no symbol for it, and its name reads "Quote".
        Key::Quote => "'",
        other => key_text(other),
    }
}

/// Why the operating system keeps `chord` for itself, if it does (MO27.1.7). Such keys never reach the app on every
/// system, so they can't be given to a shortcut; Esc is refused apart, by every caller, because it cancels.
// ponytail: the Windows key is a modifier egui doesn't report, so it can't be recorded anyway.
pub fn reserved_reason(chord: &KeyboardShortcut) -> Option<&'static str> {
    reserved_reason_on(chord, Platform::current())
}

/// [`reserved_reason`] for the keys `platform` keeps. The command key is Cmd on a Mac (MO27.1.11).
pub fn reserved_reason_on(chord: &KeyboardShortcut, platform: Platform) -> Option<&'static str> {
    let chord = normalized_chord(*chord);
    let modifiers = chord.modifiers;
    let (is_ctrl, is_alt, is_shift) = (modifiers.command, modifiers.alt, modifiers.shift);
    if platform == Platform::Mac {
        return match chord.logical_key {
            Key::Q if is_ctrl && !is_alt && !is_shift => Some("quits the app"),
            Key::H if is_ctrl && !is_alt => Some("hides the app"),
            Key::Tab if is_ctrl && !is_alt => Some("switches between apps"),
            Key::Space if is_ctrl && !is_alt && !is_shift => Some("opens Spotlight"),
            _ => None,
        };
    }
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
        assert_eq!(normalized_for(pressed, Platform::Pc), parse("Ctrl+A").unwrap().modifiers);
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
            assert!(reserved_reason_on(&parse(text).unwrap(), Platform::Pc).is_some(), "{text} is free");
        }
        for text in ["F4", "Ctrl+F4", "Alt+Shift+F4", "Ctrl+Alt+Shift+F2", "Alt+D", "Ctrl+Alt+'", "Shift+Tab"] {
            assert_eq!(reserved_reason_on(&parse(text).unwrap(), Platform::Pc), None, "{text} is reserved");
        }
    }

    #[test]
    fn caps_draw_arrows_as_arrows() {
        let pc = Look { platform: Platform::Pc, layout: KeyboardLayout::System };
        assert_eq!(display_caps(&parse("Alt+Up").unwrap(), pc), ["Alt", "↑"]);
        assert_eq!(display_caps(&parse("Ctrl+Alt+P").unwrap(), pc), ["Ctrl", "Alt", "P"]);
    }

    #[test]
    fn a_double_press_is_the_same_key_twice() {
        let press = parse_press("U U").unwrap();
        assert!(press.is_double);
        assert_eq!(press_label(&press), "U U");
        assert!(!parse_press("Ctrl+K").unwrap().is_double);
        assert!(!parse_press(" shift + cmd + d ").unwrap().is_double);
        assert_eq!(parse_press("Ctrl+K Ctrl+K").unwrap().chord, parse("Ctrl+K").unwrap());
        assert!(parse_press("U S").is_err());
        assert!(parse_press("U U U").is_err());
    }

    #[test]
    fn a_mac_names_the_set_with_cmd_and_option_and_keeps_control_apart() {
        let chord = parse("Ctrl+Alt+Shift+D").unwrap();
        let mac = Look { platform: Platform::Mac, layout: KeyboardLayout::System };
        let pc = Look { platform: Platform::Pc, layout: KeyboardLayout::System };
        assert_eq!(display_label(&chord, mac), "⌥⇧⌘D");
        assert_eq!(display_label(&chord, pc), "Ctrl+Alt+Shift+D");
        let control = Modifiers { ctrl: true, ..Modifiers::NONE };
        assert!(!normalized_for(control, Platform::Mac).command, "Control is not Cmd on a Mac");
        let cmd = Modifiers { mac_cmd: true, command: true, ..Modifiers::NONE };
        assert!(normalized_for(cmd, Platform::Mac).command);
        assert_eq!(reserved_reason_on(&parse("Ctrl+Q").unwrap(), Platform::Mac), Some("quits the app"));
        assert_eq!(reserved_reason_on(&parse("Ctrl+Q").unwrap(), Platform::Pc), None);
    }

    #[test]
    fn a_spanish_keyboard_draws_the_us_keys_with_its_own_characters() {
        let semicolon = parse("Shift+;").unwrap();
        let look = |layout| Look { platform: Platform::Pc, layout };
        assert_eq!(display_label(&semicolon, look(KeyboardLayout::PhysicalUs)), "Shift+;");
        assert_eq!(display_label(&semicolon, look(KeyboardLayout::PhysicalSpanish)), "Shift+ñ");
        let quote = parse("Ctrl+Alt+'").unwrap();
        assert_eq!(display_label(&quote, look(KeyboardLayout::PhysicalLatam)), "Ctrl+Alt+{");
        // The letters never change.
        assert_eq!(key_cap(Key::U, KeyboardLayout::PhysicalSpanish), "U");
    }
}
