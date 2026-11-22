//! Spreadsheet formulas for table cells (DR5.14.3).
//!
//! A cell whose text starts with `=` is a formula. It can use:
//! - numbers (`3`, `2.5`, always with a `.` decimal point), strings in double quotes, `TRUE` and `FALSE`;
//! - A1 references (`B3`: column B, row 3, counted in the table's stored order; `$` signs are allowed and ignored)
//!   and ranges (`A1:B4`) as function arguments;
//! - the operators `+ - * / ^`, `&` (joins text), `%` after a value (divides by 100), and the comparisons
//!   `= <> < > <= >=`;
//! - the functions SUM, IF, MIN, MAX, COUNT, AVERAGE, AND, OR, NOT, ROUND and ABS. Arguments are separated by `,`
//!   or `;` (regions that write `,` as the decimal mark use `;`).
//!
//! A formula that can't be computed shows an error code instead of a value: `#ERROR!` (it doesn't parse),
//! `#NAME?` (unknown function), `#REF!` (a reference outside the table), `#VALUE!` (text where a number is
//! needed), `#DIV/0!`, and `#CYCLE!` (it depends on itself, or on a chain of formulas deeper than
//! [`MAX_DEPTH`]).
//!
//! The module knows nothing about tables: [`evaluate_grid`] works on any [`Grid`].

use std::fmt;

/// Formulas waiting on other formulas, at most (a chain of references, each to a formula further on). Deeper
/// chains show `#CYCLE!`; evaluating the grid in row order keeps ordinary top-to-bottom chains at depth 1.
pub const MAX_DEPTH: usize = 128;

/// The value of a cell, as a formula sees it.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(FormulaError),
}

/// Why a formula has no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormulaError {
    Parse,
    Name,
    Ref,
    Value,
    DivZero,
    Cycle,
}

impl FormulaError {
    /// The code a cell shows.
    pub fn code(self) -> &'static str {
        match self {
            FormulaError::Parse => "#ERROR!",
            FormulaError::Name => "#NAME?",
            FormulaError::Ref => "#REF!",
            FormulaError::Value => "#VALUE!",
            FormulaError::DivZero => "#DIV/0!",
            FormulaError::Cycle => "#CYCLE!",
        }
    }
}

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// What a grid cell holds, for the evaluator.
#[derive(Clone, Debug, PartialEq)]
pub enum CellInput<'a> {
    /// The text after the `=`.
    Formula(&'a str),
    /// A plain cell, already read as its column's type.
    Literal(Value),
}

/// A rectangle of cells, addressed by zero-based (row, column).
pub trait Grid {
    fn row_count(&self) -> usize;
    fn column_count(&self) -> usize;
    fn cell(&self, row: usize, column: usize) -> CellInput<'_>;
}

/// Every cell's value, `[row][column]`. Formulas are computed once each, in row order.
pub fn evaluate_grid(grid: &dyn Grid) -> Vec<Vec<Value>> {
    let rows = grid.row_count();
    let columns = grid.column_count();
    let mut evaluator = Evaluator { grid, states: vec![State::Pending; rows * columns], columns, depth: 0 };
    let mut values = Vec::with_capacity(rows);
    for row in 0..rows {
        values.push((0..columns).map(|column| evaluator.value_at(row, column)).collect());
    }
    values
}

/// The value of one formula (the text after `=`) on `grid`, outside any cell.
pub fn evaluate(formula: &str, grid: &dyn Grid) -> Value {
    let columns = grid.column_count();
    let mut evaluator =
        Evaluator { grid, states: vec![State::Pending; grid.row_count() * columns], columns, depth: 0 };
    match parse(formula) {
        Ok(expr) => evaluator.scalar(&expr),
        Err(error) => Value::Error(error),
    }
}

/// The column letters of a zero-based column: 0 is `A`, 25 is `Z`, 26 is `AA`.
pub fn column_letters(column: usize) -> String {
    let mut letters = Vec::new();
    let mut rest = column + 1;
    while rest > 0 {
        let digit = (rest - 1) % 26;
        letters.push(char::from(b'A' + digit as u8));
        rest = (rest - 1) / 26;
    }
    letters.iter().rev().collect()
}

/// Reads a value as a number: booleans are 1 and 0, an empty cell is 0, text must be a number.
pub fn to_number(value: &Value) -> Result<f64, FormulaError> {
    match value {
        Value::Empty => Ok(0.0),
        Value::Number(number) => Ok(*number),
        Value::Bool(is_true) => Ok(if *is_true { 1.0 } else { 0.0 }),
        Value::Text(text) => text.trim().parse::<f64>().map_err(|_| FormulaError::Value),
        Value::Error(error) => Err(*error),
    }
}

fn to_bool(value: &Value) -> Result<bool, FormulaError> {
    match value {
        Value::Bool(is_true) => Ok(*is_true),
        Value::Text(text) if text.eq_ignore_ascii_case("true") => Ok(true),
        Value::Text(text) if text.eq_ignore_ascii_case("false") => Ok(false),
        other => to_number(other).map(|number| number != 0.0),
    }
}

/// Text of a value for `&`: numbers without a trailing `.0`.
fn to_text(value: &Value) -> Result<String, FormulaError> {
    match value {
        Value::Empty => Ok(String::new()),
        Value::Number(number) => Ok(number_text(*number)),
        Value::Text(text) => Ok(text.clone()),
        Value::Bool(is_true) => Ok(if *is_true { "TRUE" } else { "FALSE" }.to_owned()),
        Value::Error(error) => Err(*error),
    }
}

fn number_text(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1e15 { format!("{}", number as i64) } else { format!("{number}") }
}

// ---------------------------------------------------------------------------------------------------------------
// Parsing

/// A cell reference, zero-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CellRef {
    row: usize,
    column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Join,
    Equal,
    NotEqual,
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
}

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Number(f64),
    Text(String),
    Bool(bool),
    Cell(CellRef),
    Range(CellRef, CellRef),
    Negate(Box<Expr>),
    Percent(Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Text(String),
    /// A name (function, `TRUE`, `FALSE`) or a cell reference, upper-cased, `$` removed.
    Word(String),
    Symbol(&'static str),
}

const SYMBOLS: [&str; 16] = ["<=", ">=", "<>", "+", "-", "*", "/", "^", "&", "%", "=", "<", ">", "(", ")", ":"];

fn tokenize(source: &str) -> Result<Vec<Token>, FormulaError> {
    let mut tokens = Vec::new();
    let mut rest = source;
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            rest = &rest[first.len_utf8()..];
            continue;
        }
        if first == ',' || first == ';' {
            tokens.push(Token::Symbol(","));
            rest = &rest[1..];
            continue;
        }
        if let Some(symbol) = SYMBOLS.iter().find(|symbol| rest.starts_with(**symbol)) {
            tokens.push(Token::Symbol(symbol));
            rest = &rest[symbol.len()..];
            continue;
        }
        if first == '"' {
            let (text, after) = read_string(&rest[1..])?;
            tokens.push(Token::Text(text));
            rest = after;
            continue;
        }
        if first.is_ascii_digit() || first == '.' {
            let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
            let number = rest[..end].parse::<f64>().map_err(|_| FormulaError::Parse)?;
            tokens.push(Token::Number(number));
            rest = &rest[end..];
            continue;
        }
        if first.is_alphabetic() || first == '$' || first == '_' {
            let is_name_char = |c: char| c.is_alphanumeric() || c == '$' || c == '_' || c == '.';
            let end = rest.find(|c: char| !is_name_char(c)).unwrap_or(rest.len());
            tokens.push(Token::Word(rest[..end].replace('$', "").to_uppercase()));
            rest = &rest[end..];
            continue;
        }
        return Err(FormulaError::Parse);
    }
    Ok(tokens)
}

/// A string body after its opening quote; `""` inside is one quote. Returns the text and what follows it.
fn read_string(rest: &str) -> Result<(String, &str), FormulaError> {
    let mut text = String::new();
    let mut chars = rest.char_indices().peekable();
    while let Some((index, character)) = chars.next() {
        if character != '"' {
            text.push(character);
            continue;
        }
        if chars.peek().is_some_and(|(_, next)| *next == '"') {
            text.push('"');
            chars.next();
            continue;
        }
        return Ok((text, &rest[index + 1..]));
    }
    Err(FormulaError::Parse)
}

/// `B3` → row 2, column 1. `None` when the word isn't a reference.
fn cell_ref(word: &str) -> Option<CellRef> {
    let split = word.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = word.split_at(split);
    let is_letters = !letters.is_empty() && letters.chars().all(|c| c.is_ascii_uppercase());
    if !is_letters || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut column = 0usize;
    for letter in letters.bytes() {
        column = column.checked_mul(26)?.checked_add(usize::from(letter - b'A') + 1)?;
    }
    let row: usize = digits.parse().ok()?;
    if row == 0 {
        return None;
    }
    Some(CellRef { row: row - 1, column: column - 1 })
}

fn parse(source: &str) -> Result<Expr, FormulaError> {
    let tokens = tokenize(source)?;
    let mut parser = Parser { tokens, next: 0 };
    let expr = parser.comparison()?;
    if parser.next != parser.tokens.len() {
        return Err(FormulaError::Parse);
    }
    Ok(expr)
}

struct Parser {
    tokens: Vec<Token>,
    next: usize,
}

impl Parser {
    fn peek_symbol(&self) -> Option<&'static str> {
        match self.tokens.get(self.next) {
            Some(Token::Symbol(symbol)) => Some(symbol),
            _ => None,
        }
    }

    fn eat(&mut self, symbol: &str) -> bool {
        if self.peek_symbol() == Some(symbol) {
            self.next += 1;
            true
        } else {
            false
        }
    }

    fn binary_level(
        &mut self,
        operators: &[(&str, BinaryOp)],
        operand: fn(&mut Parser) -> Result<Expr, FormulaError>,
    ) -> Result<Expr, FormulaError> {
        let mut left = operand(self)?;
        'outer: loop {
            for (symbol, op) in operators {
                if self.eat(symbol) {
                    let right = operand(self)?;
                    left = Expr::Binary(*op, Box::new(left), Box::new(right));
                    continue 'outer;
                }
            }
            return Ok(left);
        }
    }

    fn comparison(&mut self) -> Result<Expr, FormulaError> {
        const OPERATORS: [(&str, BinaryOp); 6] = [
            ("<=", BinaryOp::LessOrEqual),
            (">=", BinaryOp::GreaterOrEqual),
            ("<>", BinaryOp::NotEqual),
            ("=", BinaryOp::Equal),
            ("<", BinaryOp::Less),
            (">", BinaryOp::Greater),
        ];
        self.binary_level(&OPERATORS, Parser::join)
    }

    fn join(&mut self) -> Result<Expr, FormulaError> {
        self.binary_level(&[("&", BinaryOp::Join)], Parser::additive)
    }

    fn additive(&mut self) -> Result<Expr, FormulaError> {
        self.binary_level(&[("+", BinaryOp::Add), ("-", BinaryOp::Subtract)], Parser::term)
    }

    fn term(&mut self) -> Result<Expr, FormulaError> {
        self.binary_level(&[("*", BinaryOp::Multiply), ("/", BinaryOp::Divide)], Parser::power)
    }

    fn power(&mut self) -> Result<Expr, FormulaError> {
        self.binary_level(&[("^", BinaryOp::Power)], Parser::unary)
    }

    fn unary(&mut self) -> Result<Expr, FormulaError> {
        if self.eat("-") {
            return Ok(Expr::Negate(Box::new(self.unary()?)));
        }
        if self.eat("+") {
            return self.unary();
        }
        let mut expr = self.primary()?;
        while self.eat("%") {
            expr = Expr::Percent(Box::new(expr));
        }
        Ok(expr)
    }

    fn primary(&mut self) -> Result<Expr, FormulaError> {
        let token = self.tokens.get(self.next).cloned().ok_or(FormulaError::Parse)?;
        self.next += 1;
        match token {
            Token::Number(number) => Ok(Expr::Number(number)),
            Token::Text(text) => Ok(Expr::Text(text)),
            Token::Symbol("(") => {
                let inner = self.comparison()?;
                if !self.eat(")") {
                    return Err(FormulaError::Parse);
                }
                Ok(inner)
            }
            Token::Symbol(_) => Err(FormulaError::Parse),
            Token::Word(word) => self.word(word),
        }
    }

    fn word(&mut self, word: String) -> Result<Expr, FormulaError> {
        if self.eat("(") {
            return Ok(Expr::Call(word, self.arguments()?));
        }
        if let Some(start) = cell_ref(&word) {
            if !self.eat(":") {
                return Ok(Expr::Cell(start));
            }
            let Some(Token::Word(end_word)) = self.tokens.get(self.next).cloned() else {
                return Err(FormulaError::Parse);
            };
            self.next += 1;
            let end = cell_ref(&end_word).ok_or(FormulaError::Parse)?;
            return Ok(Expr::Range(start, end));
        }
        match word.as_str() {
            "TRUE" => Ok(Expr::Bool(true)),
            "FALSE" => Ok(Expr::Bool(false)),
            _ => Err(FormulaError::Name),
        }
    }

    fn arguments(&mut self) -> Result<Vec<Expr>, FormulaError> {
        let mut arguments = Vec::new();
        if self.eat(")") {
            return Ok(arguments);
        }
        loop {
            arguments.push(self.comparison()?);
            if self.eat(")") {
                return Ok(arguments);
            }
            if !self.eat(",") {
                return Err(FormulaError::Parse);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Evaluation

#[derive(Clone, Debug, PartialEq)]
enum State {
    Pending,
    InProgress,
    Done(Value),
}

struct Evaluator<'a> {
    grid: &'a dyn Grid,
    /// One per cell, `row * columns + column`.
    states: Vec<State>,
    columns: usize,
    depth: usize,
}

impl Evaluator<'_> {
    fn value_at(&mut self, row: usize, column: usize) -> Value {
        if row >= self.grid.row_count() || column >= self.columns {
            return Value::Error(FormulaError::Ref);
        }
        let slot = row * self.columns + column;
        match &self.states[slot] {
            State::Done(value) => return value.clone(),
            State::InProgress => return Value::Error(FormulaError::Cycle),
            State::Pending => {}
        }
        let value = match self.grid.cell(row, column) {
            CellInput::Literal(value) => value,
            CellInput::Formula(source) => {
                if self.depth >= MAX_DEPTH {
                    return Value::Error(FormulaError::Cycle);
                }
                self.states[slot] = State::InProgress;
                self.depth += 1;
                let value = match parse(source) {
                    Ok(expr) => self.scalar(&expr),
                    Err(error) => Value::Error(error),
                };
                self.depth -= 1;
                value
            }
        };
        self.states[slot] = State::Done(value.clone());
        value
    }

    /// The value of an expression where one value is expected (a range there is `#VALUE!`).
    fn scalar(&mut self, expr: &Expr) -> Value {
        match self.compute(expr) {
            Ok(value) => value,
            Err(error) => Value::Error(error),
        }
    }

    fn compute(&mut self, expr: &Expr) -> Result<Value, FormulaError> {
        match expr {
            Expr::Number(number) => Ok(Value::Number(*number)),
            Expr::Text(text) => Ok(Value::Text(text.clone())),
            Expr::Bool(is_true) => Ok(Value::Bool(*is_true)),
            Expr::Cell(at) => match self.value_at(at.row, at.column) {
                Value::Error(error) => Err(error),
                value => Ok(value),
            },
            Expr::Range(..) => Err(FormulaError::Value),
            Expr::Negate(inner) => Ok(Value::Number(-to_number(&self.compute(inner)?)?)),
            Expr::Percent(inner) => Ok(Value::Number(to_number(&self.compute(inner)?)? / 100.0)),
            Expr::Binary(op, left, right) => {
                let left = self.compute(left)?;
                let right = self.compute(right)?;
                binary(*op, &left, &right)
            }
            Expr::Call(name, arguments) => self.call(name, arguments),
        }
    }

    /// Every value an argument stands for: the cells of a range, or the one value.
    fn spread(&mut self, argument: &Expr) -> Result<Vec<Value>, FormulaError> {
        let Expr::Range(start, end) = argument else {
            return Ok(vec![self.compute(argument)?]);
        };
        let (top, bottom) = (start.row.min(end.row), start.row.max(end.row));
        let (left, right) = (start.column.min(end.column), start.column.max(end.column));
        if bottom >= self.grid.row_count() || right >= self.columns {
            return Err(FormulaError::Ref);
        }
        let mut values = Vec::with_capacity((bottom - top + 1) * (right - left + 1));
        for row in top..=bottom {
            for column in left..=right {
                values.push(self.value_at(row, column));
            }
        }
        Ok(values)
    }

    /// The numbers among the arguments. Cells in ranges that hold text or nothing are skipped; a direct argument
    /// must be a number.
    fn numbers(&mut self, arguments: &[Expr]) -> Result<Vec<f64>, FormulaError> {
        let mut numbers = Vec::new();
        for argument in arguments {
            let is_range = matches!(argument, Expr::Range(..));
            for value in self.spread(argument)? {
                match value {
                    Value::Error(error) => return Err(error),
                    Value::Number(number) => numbers.push(number),
                    Value::Empty | Value::Text(_) if is_range => {}
                    Value::Bool(_) if is_range => {}
                    other => numbers.push(to_number(&other)?),
                }
            }
        }
        Ok(numbers)
    }

    fn call(&mut self, name: &str, arguments: &[Expr]) -> Result<Value, FormulaError> {
        let number = |value: f64| Ok(Value::Number(value));
        match name {
            "SUM" => number(self.numbers(arguments)?.iter().sum()),
            "MIN" => number(self.numbers(arguments)?.into_iter().reduce(f64::min).unwrap_or(0.0)),
            "MAX" => number(self.numbers(arguments)?.into_iter().reduce(f64::max).unwrap_or(0.0)),
            "COUNT" => {
                let mut count = 0usize;
                for argument in arguments {
                    count += self.spread(argument)?.iter().filter(|value| matches!(value, Value::Number(_))).count();
                }
                number(count as f64)
            }
            "AVERAGE" => {
                let numbers = self.numbers(arguments)?;
                if numbers.is_empty() {
                    return Err(FormulaError::DivZero);
                }
                number(numbers.iter().sum::<f64>() / numbers.len() as f64)
            }
            "IF" => {
                if !(2..=3).contains(&arguments.len()) {
                    return Err(FormulaError::Value);
                }
                if to_bool(&self.compute(&arguments[0])?)? {
                    self.compute(&arguments[1])
                } else {
                    arguments.get(2).map_or(Ok(Value::Bool(false)), |otherwise| self.compute(otherwise))
                }
            }
            "AND" | "OR" => {
                let mut flags = Vec::new();
                for argument in arguments {
                    for value in self.spread(argument)? {
                        flags.push(to_bool(&value)?);
                    }
                }
                let is_and = name == "AND";
                Ok(Value::Bool(if is_and { flags.iter().all(|f| *f) } else { flags.iter().any(|f| *f) }))
            }
            "NOT" => match arguments {
                [only] => Ok(Value::Bool(!to_bool(&self.compute(only)?)?)),
                _ => Err(FormulaError::Value),
            },
            "ABS" => match arguments {
                [only] => number(to_number(&self.compute(only)?)?.abs()),
                _ => Err(FormulaError::Value),
            },
            "ROUND" => {
                let (value, digits) = match arguments {
                    [value] => (to_number(&self.compute(value)?)?, 0.0),
                    [value, digits] => (to_number(&self.compute(value)?)?, to_number(&self.compute(digits)?)?),
                    _ => return Err(FormulaError::Value),
                };
                let factor = 10f64.powi(digits.trunc() as i32);
                number((value * factor).round() / factor)
            }
            _ => Err(FormulaError::Name),
        }
    }
}

fn binary(op: BinaryOp, left: &Value, right: &Value) -> Result<Value, FormulaError> {
    use BinaryOp as B;
    let numbers = || -> Result<(f64, f64), FormulaError> { Ok((to_number(left)?, to_number(right)?)) };
    match op {
        B::Add => numbers().map(|(a, b)| Value::Number(a + b)),
        B::Subtract => numbers().map(|(a, b)| Value::Number(a - b)),
        B::Multiply => numbers().map(|(a, b)| Value::Number(a * b)),
        B::Divide => {
            let (a, b) = numbers()?;
            if b == 0.0 { Err(FormulaError::DivZero) } else { Ok(Value::Number(a / b)) }
        }
        B::Power => numbers().map(|(a, b)| Value::Number(a.powf(b))),
        B::Join => Ok(Value::Text(to_text(left)? + &to_text(right)?)),
        B::Equal => compare(left, right).map(|order| Value::Bool(order.is_eq())),
        B::NotEqual => compare(left, right).map(|order| Value::Bool(order.is_ne())),
        B::Less => compare(left, right).map(|order| Value::Bool(order.is_lt())),
        B::Greater => compare(left, right).map(|order| Value::Bool(order.is_gt())),
        B::LessOrEqual => compare(left, right).map(|order| Value::Bool(order.is_le())),
        B::GreaterOrEqual => compare(left, right).map(|order| Value::Bool(order.is_ge())),
    }
}

/// Numbers compare as numbers, anything else as case-insensitive text. An empty cell is 0 next to a number and ""
/// next to text.
fn compare(left: &Value, right: &Value) -> Result<std::cmp::Ordering, FormulaError> {
    let is_numeric = |value: &Value| matches!(value, Value::Number(_) | Value::Bool(_) | Value::Empty);
    if is_numeric(left) && is_numeric(right) {
        let (a, b) = (to_number(left)?, to_number(right)?);
        return Ok(a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal));
    }
    Ok(to_text(left)?.to_lowercase().cmp(&to_text(right)?.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid from rows of cell texts: `=` starts a formula, a number reads as a number, the rest is text.
    struct TextGrid(Vec<Vec<String>>);

    impl Grid for TextGrid {
        fn row_count(&self) -> usize {
            self.0.len()
        }

        fn column_count(&self) -> usize {
            self.0.first().map_or(0, Vec::len)
        }

        fn cell(&self, row: usize, column: usize) -> CellInput<'_> {
            let text = self.0[row][column].as_str();
            if let Some(formula) = text.strip_prefix('=') {
                return CellInput::Formula(formula);
            }
            if text.is_empty() {
                return CellInput::Literal(Value::Empty);
            }
            match text.parse::<f64>() {
                Ok(number) => CellInput::Literal(Value::Number(number)),
                Err(_) => CellInput::Literal(Value::Text(text.to_owned())),
            }
        }
    }

    fn text_grid(rows: &[Vec<&str>]) -> TextGrid {
        TextGrid(rows.iter().map(|row| row.iter().map(|text| text.to_string()).collect()).collect())
    }

    fn value(rows: &[Vec<&str>], row: usize, column: usize) -> Value {
        evaluate_grid(&text_grid(rows))[row][column].clone()
    }

    #[test]
    fn column_letters_go_past_z() {
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(25), "Z");
        assert_eq!(column_letters(26), "AA");
        assert_eq!(column_letters(701), "ZZ");
        assert_eq!(cell_ref("AA10"), Some(CellRef { row: 9, column: 26 }));
        assert_eq!(cell_ref("A0"), None);
    }

    #[test]
    fn arithmetic_follows_precedence_and_percent() {
        let grid = [vec!["=1+2*3", "=(1+2)*3", "=2^3^2", "=-2^2", "=50%*10", "=\"a\"&1&TRUE"]];
        assert_eq!(value(&grid, 0, 0), Value::Number(7.0));
        assert_eq!(value(&grid, 0, 1), Value::Number(9.0));
        assert_eq!(value(&grid, 0, 2), Value::Number(64.0), "^ reads left to right, as in spreadsheets");
        assert_eq!(value(&grid, 0, 3), Value::Number(4.0), "unary minus binds tighter than ^");
        assert_eq!(value(&grid, 0, 4), Value::Number(5.0));
        assert_eq!(value(&grid, 0, 5), Value::Text("a1TRUE".into()));
    }

    #[test]
    fn sum_min_max_count_and_average_read_ranges_and_skip_text() {
        let grid = [
            vec!["3", "x", "=SUM(A1:A3)", "=MIN(A1:A3)", "=MAX(A1:A3, 10)", "=COUNT(A1:B3)", "=AVERAGE(A1:A3)"],
            vec!["5", "", "", "", "", "", ""],
            vec!["", "7", "", "", "", "", ""],
        ];
        assert_eq!(value(&grid, 0, 2), Value::Number(8.0));
        assert_eq!(value(&grid, 0, 3), Value::Number(3.0));
        assert_eq!(value(&grid, 0, 4), Value::Number(10.0));
        assert_eq!(value(&grid, 0, 5), Value::Number(3.0));
        assert_eq!(value(&grid, 0, 6), Value::Number(4.0));
    }

    #[test]
    fn if_and_comparisons_pick_a_branch() {
        let grid = [vec![
            "4",
            "=IF(A1>3, \"big\", \"small\")",
            "=IF(A1<>4; 1)",
            "=AND(A1>=4, NOT(A1=5))",
            "=ROUND(2.345, 2)",
        ]];
        assert_eq!(value(&grid, 0, 1), Value::Text("big".into()));
        assert_eq!(value(&grid, 0, 2), Value::Bool(false), "`;` separates arguments too");
        assert_eq!(value(&grid, 0, 3), Value::Bool(true));
        assert_eq!(value(&grid, 0, 4), Value::Number(2.35));
    }

    #[test]
    fn broken_formulas_show_their_error_code() {
        let grid = [vec!["=1/0", "=SUM(", "=FOO(1)", "=Z9", "=\"a\"*2", "=B1", "=AVERAGE(Z1:Z2)", "x"]];
        let codes: Vec<String> = evaluate_grid(&text_grid(&grid))[0]
            .iter()
            .map(|value| match value {
                Value::Error(error) => error.code().to_owned(),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(codes, ["#DIV/0!", "#ERROR!", "#NAME?", "#REF!", "#VALUE!", "#ERROR!", "#REF!", "Text(\"x\")"]);
    }

    #[test]
    fn a_formula_that_depends_on_itself_is_a_cycle() {
        let grid = [vec!["=B1+1", "=A1+1", "=C1"]];
        assert_eq!(value(&grid, 0, 0), Value::Error(FormulaError::Cycle));
        assert_eq!(value(&grid, 0, 2), Value::Error(FormulaError::Cycle));
    }

    #[test]
    fn errors_spread_to_the_formulas_that_use_them() {
        let grid = [vec!["=1/0", "=A1+1", "=SUM(A1:A1)"]];
        assert_eq!(value(&grid, 0, 1), Value::Error(FormulaError::DivZero));
        assert_eq!(value(&grid, 0, 2), Value::Error(FormulaError::DivZero));
    }

    #[test]
    fn a_long_chain_of_references_down_the_rows_evaluates() {
        // Each row adds one to the row above it.
        let mut rows = vec![vec!["1".to_owned()]];
        rows.extend((1..2_000).map(|row| vec![format!("=A{row}+1")]));
        let values = evaluate_grid(&TextGrid(rows));
        assert_eq!(values[1_999][0], Value::Number(2_000.0));
    }

    #[test]
    fn a_chain_of_forward_references_deeper_than_the_limit_is_a_cycle() {
        let mut rows: Vec<Vec<String>> = (1..=MAX_DEPTH + 10).map(|row| vec![format!("=A{}+1", row + 1)]).collect();
        rows.push(vec!["1".to_owned()]);
        let values = evaluate_grid(&TextGrid(rows));
        assert_eq!(values[0][0], Value::Error(FormulaError::Cycle));
        assert_eq!(values[MAX_DEPTH + 5][0], Value::Number(6.0), "cells near the end still compute");
    }
}
