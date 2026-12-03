//! Numbers as the user reads them (Settings › Language and region › Number format): the decimal mark and the grouping
//! of thousands. Tables use the same region (`canvas/cards/table/display.rs`), so a number reads the same in a
//! table cell, a count and a file size.
//!
//! The format is one of the table regions (`fc_core::kinds::table::cell::Region`): "1,234.56" is `en-US`, "1.234,56"
//! `es-ES` and "1 234,56" `fr-FR`. "Same as this computer" is the region of the computer's locale.

use fc_core::kinds::table::cell::{self, Region};
use fc_core::remote::NumberFormat;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

/// The saved number format, as the index of its variant in [`FORMATS`], for lock-free reads.
static SAVED_FORMAT: AtomicU8 = AtomicU8::new(0);
/// The saved default currency (an ISO 4217 code). Shared, so reading it for every currency cell is a pointer copy.
static SAVED_CURRENCY: Mutex<Option<Arc<str>>> = Mutex::new(None);

/// Every format, in the order the Settings select lists them.
pub const FORMATS: [NumberFormat; 4] = [
    NumberFormat::SameAsComputer,
    NumberFormat::PointDecimal,
    NumberFormat::CommaDecimal,
    NumberFormat::SpaceCommaDecimal,
];

/// Mirrors the saved preference (called by `prefs.rs` at startup and on every change).
pub fn set_saved_format(format: NumberFormat) {
    let index = FORMATS.iter().position(|known| *known == format).unwrap_or(0);
    SAVED_FORMAT.store(u8::try_from(index).unwrap_or(0), Ordering::Relaxed);
}

/// The number format saved in the preferences.
pub fn saved_format() -> NumberFormat {
    FORMATS.get(usize::from(SAVED_FORMAT.load(Ordering::Relaxed))).copied().unwrap_or_default()
}

/// Mirrors the saved default currency (called by `prefs.rs` at startup and on every change).
pub fn set_saved_currency(code: Option<&str>) {
    if let Ok(mut saved) = SAVED_CURRENCY.lock() {
        *saved = code.map(Arc::from);
    }
}

/// The default currency saved in the preferences.
pub fn saved_currency() -> Option<Arc<str>> {
    SAVED_CURRENCY.lock().ok().and_then(|saved| saved.clone())
}

/// The currency table columns that name none are written in: the user's choice. `None`: the region's own.
pub fn default_currency() -> Option<Arc<str>> {
    currency_in_use()
}

#[cfg(not(test))]
fn currency_in_use() -> Option<Arc<str>> {
    saved_currency()
}

/// In tests: none, unless the test chose a currency for its thread ([`with_currency`]).
#[cfg(test)]
fn currency_in_use() -> Option<Arc<str>> {
    FORCED_CURRENCY.with(|forced| forced.borrow().clone())
}

#[cfg(test)]
thread_local! {
    static FORCED_CURRENCY: std::cell::RefCell<Option<Arc<str>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `body` with `code` as the default currency on this thread only.
#[cfg(test)]
pub fn with_currency<R>(code: &str, body: impl FnOnce() -> R) -> R {
    struct Restore(Option<Arc<str>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            FORCED_CURRENCY.with(|forced| *forced.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(FORCED_CURRENCY.with(|forced| forced.borrow_mut().replace(Arc::from(code))));
    body()
}

/// The number format in use: the saved one.
#[cfg(not(test))]
fn format_in_use() -> NumberFormat {
    saved_format()
}

/// In tests: the computer's, unless the test chose a format for its thread ([`with_format`]), so a test can't change
/// how another test's numbers read.
#[cfg(test)]
fn format_in_use() -> NumberFormat {
    FORCED_FORMAT.with(std::cell::Cell::get).unwrap_or_default()
}

#[cfg(test)]
thread_local! {
    static FORCED_FORMAT: std::cell::Cell<Option<NumberFormat>> = const { std::cell::Cell::new(None) };
}

/// Runs `body` with numbers written in `format` on this thread only.
#[cfg(test)]
pub fn with_format<R>(format: NumberFormat, body: impl FnOnce() -> R) -> R {
    struct Restore(Option<NumberFormat>);
    impl Drop for Restore {
        fn drop(&mut self) {
            FORCED_FORMAT.with(|forced| forced.set(self.0));
        }
    }
    let _restore = Restore(FORCED_FORMAT.with(|forced| forced.replace(Some(format))));
    body()
}

/// The table region a number format writes in; `None` for "same as this computer".
pub fn region_of(format: NumberFormat) -> Option<Region> {
    match format {
        NumberFormat::SameAsComputer => None,
        NumberFormat::PointDecimal => Some(Region::EnUs),
        NumberFormat::CommaDecimal => Some(Region::EsEs),
        NumberFormat::SpaceCommaDecimal => Some(Region::FrFr),
    }
}

/// The region the user's numbers are written in: their choice, else the computer's (`LC_ALL`, `LC_NUMERIC`, `LANG`,
/// read once), else US English.
pub fn region() -> Region {
    region_of(format_in_use()).unwrap_or_else(computer_region)
}

/// The region the computer is set to, read once. Tests never read the machine's locale, so they pass anywhere: it is
/// the default region (US English) there.
#[cfg(test)]
pub fn computer_region() -> Region {
    Region::default()
}

/// The region the computer is set to, read once.
#[cfg(not(test))]
pub fn computer_region() -> Region {
    static REGION: std::sync::OnceLock<Region> = std::sync::OnceLock::new();
    *REGION.get_or_init(|| {
        let locale = ["LC_ALL", "LC_NUMERIC", "LANG"]
            .into_iter()
            .filter_map(|name| std::env::var(name).ok())
            .find(|value| !value.is_empty());
        locale.and_then(|locale| Region::from_locale(&locale)).unwrap_or_default()
    })
}

/// A table column's number as its cells show it: money with no currency of its own is written in the user's
/// default currency when they chose one, otherwise as `cell::format_number_as` writes it.
pub fn table_number(number: f64, column: &fc_core::kinds::TableColumn, region: Region) -> String {
    let has_own_currency = column.currency.is_some();
    if column.kind == fc_core::kinds::ColumnKind::Currency
        && !has_own_currency
        && let Some(code) = default_currency()
    {
        return cell::format_currency(number, &code, region);
    }
    cell::format_number_as(number, column, region)
}

/// `value` with `decimals` decimals, grouped by thousands, in the user's format: "1,234.50" or "1.234,50".
pub fn number_label(value: f64, decimals: usize) -> String {
    cell::format_number(value, Some(decimals), region())
}

/// A whole count grouped by thousands in the user's format: "12,345" or "12.345".
pub fn count_label(count: usize) -> String {
    // Counts past 2^53 lose their last digits as a float; no count in the app comes near.
    cell::format_number(count as f64, Some(0), region())
}

/// The example of a format as the Settings select shows it: "1,234.56".
pub fn example(format: NumberFormat) -> String {
    let region = region_of(format).unwrap_or_else(computer_region);
    cell::format_number(1234.56, Some(2), region)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_format_writes_its_marks() {
        assert_eq!(example(NumberFormat::PointDecimal), "1,234.56");
        assert_eq!(example(NumberFormat::CommaDecimal), "1.234,56");
        assert_eq!(example(NumberFormat::SpaceCommaDecimal), "1\u{202F}234,56");
    }

    #[test]
    fn same_as_the_computer_is_the_computers_region_and_a_pick_overrides_it() {
        assert_eq!(region_of(NumberFormat::SameAsComputer), None);
        assert_eq!(region_of(NumberFormat::CommaDecimal), Some(Region::EsEs));
        assert_eq!(region(), computer_region());
        with_format(NumberFormat::CommaDecimal, || {
            assert_eq!(region(), Region::EsEs);
            assert_eq!(number_label(1234567.891, 2), "1.234.567,89");
            assert_eq!(count_label(12_345), "12.345");
        });
        with_format(NumberFormat::PointDecimal, || {
            assert_eq!(number_label(1234567.891, 2), "1,234,567.89");
            assert_eq!(count_label(999), "999");
        });
        assert_eq!(region(), computer_region(), "the thread's format went back");
    }

    #[test]
    fn money_without_a_currency_of_its_own_takes_the_default_one_and_money_with_one_keeps_it() {
        use fc_core::kinds::{ColumnKind, TableColumn};
        let money = TableColumn { kind: ColumnKind::Currency, ..TableColumn::named("Cost") };
        let euros = TableColumn { currency: Some("EUR".to_owned()), ..money.clone() };
        let plain = TableColumn { kind: ColumnKind::Number, ..TableColumn::named("Count") };
        assert_eq!(table_number(1234.5, &money, Region::EnUs), "$1,234.50", "the region's currency without a choice");
        with_currency("GBP", || {
            assert_eq!(table_number(1234.5, &money, Region::EnUs), "\u{a3}1,234.50");
            assert_eq!(table_number(1234.5, &euros, Region::EnUs), "\u{20ac}1,234.50", "the column's own wins");
            assert_eq!(table_number(1234.5, &plain, Region::EnUs), "1,234.5", "only money is affected");
        });
        with_currency("COP", || {
            assert_eq!(table_number(1234.5, &money, Region::EsEs), "1.234,50 COP", "an unknown symbol shows the code");
        });
        assert_eq!(default_currency(), None, "the thread's currency went back");
    }

    #[test]
    fn the_saved_currency_is_mirrored_whatever_this_thread_shows() {
        set_saved_currency(Some("COP"));
        assert_eq!(saved_currency().as_deref(), Some("COP"));
        assert_eq!(default_currency(), None, "tests read their own thread's currency, never the saved one");
        set_saved_currency(None);
        assert_eq!(saved_currency(), None);
    }

    #[test]
    fn a_format_list_has_every_variant_once_so_the_saved_index_never_misreads() {
        for format in FORMATS {
            set_saved_format(format);
            assert_eq!(saved_format(), format);
        }
        set_saved_format(NumberFormat::SameAsComputer);
        assert_eq!(region(), computer_region(), "tests read their own thread's format, never the saved one");
    }
}
