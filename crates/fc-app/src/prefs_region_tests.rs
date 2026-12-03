//! The language and region preferences (DR18): they are saved with the others, an older file reads as English with
//! the computer's numbers, a bad currency is refused before it changes anything, and the language and the number
//! format reach `i18n` through the one path every preference takes.

use super::*;
use fc_core::remote::PrefsSet;

fn lock() -> std::sync::MutexGuard<'static, ()> {
    crate::settings::tests::shared_preferences_turn()
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    std::env::temp_dir().join(format!("fc-prefs-region-{tag}-{}-{nanos}", std::process::id()))
}

#[test]
fn the_language_the_number_format_and_the_currency_survive_a_restart() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("frankencanvas").join(FILE_NAME);
    let chosen = Prefs {
        language: Language::Spanish,
        number_format: NumberFormat::CommaDecimal,
        currency: Some("COP".to_owned()),
        ..Prefs::default()
    };
    save(&path, &chosen).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"spanish\"") && text.contains("\"comma_decimal\"") && text.contains("\"COP\""), "{text}");
    assert_eq!(load(&path), chosen);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_from_before_the_region_preferences_reads_as_english_with_the_computers_numbers() {
    let prefs: Prefs = serde_json::from_str(r#"{"theme":"dark","week_start":"sunday"}"#).unwrap();
    assert_eq!(prefs.language, Language::English);
    assert_eq!(prefs.number_format, NumberFormat::SameAsComputer);
    assert_eq!(prefs.currency, None);
    let written = serde_json::to_string(&prefs).unwrap();
    assert!(!written.contains("currency"), "no currency chosen, no key: {written}");
}

#[test]
fn an_unknown_language_or_number_format_in_the_file_falls_back_to_the_defaults_of_the_whole_file() {
    // A file that names a language this build doesn't know (written by a newer app) is read as the defaults, like
    // any file that doesn't parse: the preferences are never half-applied.
    let dir = temp_dir("newer");
    let path = dir.join("frankencanvas").join(FILE_NAME);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"theme":"dark","language":"klingon"}"#).unwrap();
    assert_eq!(load(&path), Prefs::default());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_currency_is_three_capital_letters_and_anything_else_is_refused() {
    for good in ["EUR", "COP", "USD", "JPY"] {
        let set = PrefsSet { currency: Some(Some(good.to_owned())), ..Default::default() };
        assert_eq!(check(&set), Ok(()), "{good}");
    }
    let huge = "A".repeat(10_000);
    for bad in ["", "eur", "Eur", "EU", "EURO", "€€€", "E R", "é\u{301}é", huge.as_str()] {
        let set = PrefsSet { currency: Some(Some(bad.to_owned())), ..Default::default() };
        let error = check(&set).expect_err(bad);
        assert!(error.contains("currency"), "{error}");
    }
    let clear = PrefsSet { currency: Some(None), ..Default::default() };
    assert_eq!(check(&clear), Ok(()), "null gives the region's currency back");
}

#[test]
fn a_prefs_set_changes_only_the_region_fields_it_names() {
    let mut prefs = Prefs { currency: Some("EUR".to_owned()), ..Prefs::default() };
    let set = PrefsSet {
        language: Some(Language::Spanish),
        number_format: Some(NumberFormat::SpaceCommaDecimal),
        ..Default::default()
    };
    patch(&mut prefs, &set);
    assert_eq!((prefs.language, prefs.number_format), (Language::Spanish, NumberFormat::SpaceCommaDecimal));
    assert_eq!(prefs.currency.as_deref(), Some("EUR"), "a field left out changes nothing");
    assert_eq!(prefs.week_start, WeekStart::Monday);

    let change_currency = PrefsSet { currency: Some(Some("COP".to_owned())), ..Default::default() };
    patch(&mut prefs, &change_currency);
    assert_eq!(prefs.currency.as_deref(), Some("COP"));
    let clear = PrefsSet { currency: Some(None), ..Default::default() };
    patch(&mut prefs, &clear);
    assert_eq!(prefs.currency, None);
    assert_eq!(prefs.language, Language::Spanish);
}

#[test]
fn choosing_a_language_or_a_number_format_reaches_the_interface_and_a_refused_value_changes_nothing() {
    let _turn = lock();
    let set = PrefsSet {
        language: Some(Language::Spanish),
        number_format: Some(NumberFormat::CommaDecimal),
        currency: Some(Some("COP".to_owned())),
        ..Default::default()
    };
    apply_set(&set).expect("valid");
    assert_eq!(crate::i18n::saved_language(), Language::Spanish);
    assert_eq!(crate::i18n::numbers::saved_format(), NumberFormat::CommaDecimal);
    assert_eq!(crate::i18n::numbers::saved_currency().as_deref(), Some("COP"));

    let refused =
        PrefsSet { language: Some(Language::English), currency: Some(Some("pesos".to_owned())), ..Default::default() };
    assert!(apply_set(&refused).is_err());
    assert_eq!(crate::i18n::saved_language(), Language::Spanish, "a refusal changes nothing, the language included");
    assert_eq!(crate::i18n::numbers::saved_currency().as_deref(), Some("COP"));

    let back = PrefsSet {
        language: Some(Language::English),
        number_format: Some(NumberFormat::SameAsComputer),
        currency: Some(None),
        ..Default::default()
    };
    apply_set(&back).expect("valid");
    assert_eq!(crate::i18n::saved_language(), Language::English);
    assert_eq!(crate::i18n::numbers::saved_format(), NumberFormat::SameAsComputer);
    assert_eq!(crate::i18n::numbers::saved_currency(), None);
}
