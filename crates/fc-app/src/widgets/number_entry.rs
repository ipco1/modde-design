//! Interprets an edited number before its widget builds the usual numeric Command.

use fc_core::formula::{self, CellInput, Grid, Value};

/// Bound the length before handing typed or pasted input to the spreadsheet expression parser.
const MAX_EXPRESSION_BYTES: usize = 128;

struct Current(f64);

impl Grid for Current {
    fn row_count(&self) -> usize { 1 }
    fn column_count(&self) -> usize { 1 }
    fn cell(&self, _row: usize, _column: usize) -> CellInput<'_> {
        CellInput::Literal(Value::Number(self.0))
    }
}

/// Parses arithmetic and a relative `Mixed` prefix (evaluate it once per selected item).
/// `percent_unit` is true if the displayed value itself is in percentage points, e.g. opacity 75.
#[cfg_attr(not(test), expect(dead_code, reason = "The Design inspector opts in after track integration."))]
pub(crate) fn evaluate(input: &str, current: f64, percent_unit: bool) -> Result<f64, &'static str> {
    let input = input.trim();
    if input.len() > MAX_EXPRESSION_BYTES {
        return Err("The number expression is too long");
    }
    if let Ok(number) = input.parse::<f64>() {
        return finite(number);
    }
    let mut expression = input;
    let relative = input.get(..5).is_some_and(|prefix| prefix.eq_ignore_ascii_case("mixed"));
    if relative {
        expression = input[5..].trim_start();
        if !expression.starts_with(['+', '-', '*', '/', '^']) {
            return Err("Enter an operation after Mixed");
        }
    }
    if !expression.bytes().all(|byte| {
        byte.is_ascii_digit() || matches!(byte, b'.' | b'+' | b'-' | b'*' | b'/' | b'^' | b'(' | b')' | b'%')
            || byte.is_ascii_whitespace()
    }) {
        return Err("Use a number or an arithmetic expression");
    }
    // ponytail: a standalone percentage scales the current value in a unitless field; in a percent field,
    // it denotes percentage points. Within arithmetic a percentage is a fraction.
    if !relative
        && let Some(number) = expression.strip_suffix('%').and_then(|part| part.trim_end().parse::<f64>().ok())
    {
        return finite(if percent_unit { number } else { current * (number / 100.0) });
    }
    let source = if relative { format!("A1{expression}") } else { expression.to_owned() };
    match formula::evaluate(&source, &Current(current)) {
        Value::Number(number) => finite(number),
        Value::Error(formula::FormulaError::DivZero) => Err("Cannot divide by zero"),
        _ => Err("Use a number or an arithmetic expression"),
    }
}

fn finite(number: f64) -> Result<f64, &'static str> {
    if number.is_finite() { Ok(number) } else { Err("The number is outside the supported range") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_entry_handles_formulas_and_applies_mixed_to_each_original() {
        assert_eq!(evaluate("10*(2+3)", 0.0, false), Ok(50.0));
        assert_eq!(evaluate("Mixed+100", 40.0, false), Ok(140.0));
        assert_eq!(evaluate("Mixed+100", 90.0, false), Ok(190.0));
        assert_eq!(evaluate("Mixed*50%", 150.0, false), Ok(75.0));
        assert_eq!(evaluate("50%", 200.0, false), Ok(100.0));
        assert_eq!(evaluate("50%", 200.0, true), Ok(50.0));
    }

    #[test]
    fn number_entry_rejects_invalid_expressions_instead_of_changing_the_value() {
        for invalid in ["NaN", "1/0", "Mixed42", "A1+2", "SUM(3)", "23 trash", "("] {
            assert!(evaluate(invalid, 10.0, false).is_err(), "{invalid}");
        }
    }
}
