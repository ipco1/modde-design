//! What one call and one minute of calls may do (DR16.6), and the idempotency key that makes a retried call safe.
//!
//! Everything an agent sends is outside data, and an agent can loop. So the server bounds a request's size and the
//! length of any list in it, refuses a minute that has too many calls or too many calls that change the board, and
//! can answer a repeated call without applying it twice. Every refusal is a tool error that says what the limit is
//! and what to do (wait, or send fewer, bigger calls). The limits are per server process, which is one agent
//! session; the app has none of its own.

use serde_json::Value;
use std::collections::VecDeque;
use std::io::{self, BufRead};
use std::time::{Duration, Instant};

/// Largest request line the server reads (bytes). A request carries file contents as base64, so this is the
/// biggest file one call can bring (about 48 MB); bigger ones go in by `path`.
// ponytail: 64 MiB is my call: it covers a base64 PDF or a short video, and the server holds the line in memory
// (the parsed JSON roughly doubles it). Raise it when a scenario needs bigger inline files.
pub const MAX_REQUEST_BYTES: usize = 64 * 1024 * 1024;

/// Longest list in any argument. `items_create` has its own, smaller caps (500 items, 1 000 links).
// ponytail: 10 000 is 20 times the batch of items; a dense pen path or a long id list still fits. Tools that look
// each id up on the board walk it once per id, so a million ids would stall the server; this stops that.
pub const MAX_LIST_LEN: usize = 10_000;

/// Files one `media_import` or `file_import` call takes. Each is copied (or downloaded) into the project.
// ponytail: 200 files of a few MB is a minute of copying; a bigger drop goes in as several calls.
pub const MAX_FILES_PER_IMPORT: usize = 200;

/// Calls of any kind the server answers in one minute.
// ponytail: 600 is 10 a second. An agent thinking between calls makes a few a minute and a script that reads a
// board in a loop stays under it; a runaway loop is stopped in a minute. Set `FC_MCP_CALLS_PER_MINUTE` to change.
pub const DEFAULT_CALLS_PER_MINUTE: u32 = 600;

/// Calls that change something the server accepts in one minute.
// ponytail: 300 is 5 a second sustained. `items_create` makes 500 items in one call, so a real board needs a
// handful; this only stops loops that create one card at a time without end. `FC_MCP_CHANGES_PER_MINUTE` sets it.
pub const DEFAULT_CHANGES_PER_MINUTE: u32 = 300;

/// The length of the sliding window the per-minute limits count in.
const MINUTE: Duration = Duration::from_secs(60);

/// How long a call's result is kept for its idempotency key.
// ponytail: 10 minutes covers a client that retries after a timeout and an agent that repeats a step later in the
// same task, and is short enough that a key can be reused for new work the next day.
pub const IDEMPOTENCY_WINDOW: Duration = Duration::from_secs(10 * 60);

/// Results kept for idempotency keys; the oldest go first.
const MAX_REMEMBERED_CALLS: usize = 256;

/// Longest idempotency key (characters).
const MAX_KEY_CHARS: usize = 128;

/// The name of the argument that carries the idempotency key. The server takes it out before the tool sees it.
pub const KEY_ARGUMENT: &str = "idempotency_key";

/// The per-minute limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub calls_per_minute: u32,
    pub changes_per_minute: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { calls_per_minute: DEFAULT_CALLS_PER_MINUTE, changes_per_minute: DEFAULT_CHANGES_PER_MINUTE }
    }
}

impl Limits {
    /// The defaults, with `FC_MCP_CALLS_PER_MINUTE` and `FC_MCP_CHANGES_PER_MINUTE` read from the environment.
    /// A value that isn't a whole number above zero is ignored.
    pub fn from_env() -> Self {
        let read = |name: &str, default: u32| {
            let parsed = std::env::var(name).ok().and_then(|text| text.trim().parse::<u32>().ok());
            parsed.filter(|value| *value > 0).unwrap_or(default)
        };
        Limits {
            calls_per_minute: read("FC_MCP_CALLS_PER_MINUTE", DEFAULT_CALLS_PER_MINUTE),
            changes_per_minute: read("FC_MCP_CHANGES_PER_MINUTE", DEFAULT_CHANGES_PER_MINUTE),
        }
    }
}

/// Counts events in the last minute against a maximum.
#[derive(Debug, Default)]
pub struct MinuteWindow {
    events: VecDeque<Instant>,
}

impl MinuteWindow {
    /// Forgets the events older than a minute.
    fn prune(&mut self, now: Instant) {
        while self.events.front().is_some_and(|first| now.saturating_duration_since(*first) >= MINUTE) {
            self.events.pop_front();
        }
    }

    /// Whether one more event fits under `max` at `now`; if not, how long until one does.
    pub fn room(&mut self, max: u32, now: Instant) -> Result<(), Duration> {
        self.prune(now);
        if self.events.len() < max as usize {
            return Ok(());
        }
        // The window frees a place when its oldest event turns a minute old.
        let oldest = self.events.front().copied().unwrap_or(now);
        Err((oldest + MINUTE).saturating_duration_since(now))
    }

    pub fn record(&mut self, now: Instant) {
        self.events.push_back(now);
    }
}

/// The refusal for a minute with too many calls (`what` is "calls" or "changes").
pub fn rate_refusal(what: &str, max: u32, wait: Duration) -> String {
    let seconds = wait.as_secs() + 1;
    format!(
        "rate limit: this server accepts {max} {what} per minute and that many were made in the last minute. \
         Wait {seconds} s and try again, and send fewer, bigger calls (items_create makes up to 500 items and their \
         links in one call)."
    )
}

/// Refuses a call whose arguments hold a list longer than [`MAX_LIST_LEN`], and says which one.
pub fn check_arguments(arguments: &Value) -> Result<(), String> {
    match find_long_list(arguments, "arguments") {
        Some(path) => Err(format!("{path} has more than {MAX_LIST_LEN} entries; send them in several calls")),
        None => Ok(()),
    }
}

/// The path of the first list longer than the maximum, as `arguments.items[3].points`.
fn find_long_list(value: &Value, path: &str) -> Option<String> {
    match value {
        Value::Array(list) if list.len() > MAX_LIST_LEN => Some(path.to_owned()),
        Value::Array(list) => {
            list.iter().enumerate().find_map(|(index, entry)| find_long_list(entry, &format!("{path}[{index}]")))
        }
        Value::Object(map) => map.iter().find_map(|(key, entry)| find_long_list(entry, &format!("{path}.{key}"))),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => None,
    }
}

/// Takes the idempotency key out of a call's arguments. `Ok(None)` when there is none.
pub fn take_key(arguments: &mut Value) -> Result<Option<String>, String> {
    let Some(object) = arguments.as_object_mut() else { return Ok(None) };
    let Some(key) = object.remove(KEY_ARGUMENT) else { return Ok(None) };
    match key {
        Value::Null => Ok(None),
        Value::String(text) if !text.trim().is_empty() && text.chars().count() <= MAX_KEY_CHARS => Ok(Some(text)),
        _ => Err(format!("`{KEY_ARGUMENT}` must be a text of 1 to {MAX_KEY_CHARS} characters")),
    }
}

/// One remembered call.
#[derive(Debug)]
struct Remembered {
    key: String,
    tool: String,
    arguments: Value,
    result: Result<Value, String>,
    at: Instant,
}

/// The results of calls that carried an idempotency key and changed something.
#[derive(Debug, Default)]
pub struct Replays {
    calls: VecDeque<Remembered>,
}

/// What a key says about a call.
#[derive(Debug, PartialEq)]
pub enum KeyMatch {
    /// A new key: run the call.
    New,
    /// The same call was made before: answer with this result and apply nothing.
    Same(Result<Value, String>),
}

impl Replays {
    fn prune(&mut self, now: Instant) {
        self.calls.retain(|call| now.saturating_duration_since(call.at) < IDEMPOTENCY_WINDOW);
    }

    /// Whether `key` was used before for this same `tool` and `arguments`. The same key with another tool or other
    /// arguments is a mistake the agent hears about, since replaying the old result would hide that its new call
    /// didn't run.
    pub fn check(&mut self, key: &str, tool: &str, arguments: &Value, now: Instant) -> Result<KeyMatch, String> {
        self.prune(now);
        let Some(call) = self.calls.iter().find(|call| call.key == key) else { return Ok(KeyMatch::New) };
        if call.tool == tool && call.arguments == *arguments {
            return Ok(KeyMatch::Same(call.result.clone()));
        }
        Err(format!(
            "`{KEY_ARGUMENT}` {key:?} was already used for {} with other arguments, and its result is kept for \
             {} minutes. Use a new key for a new call, or send the same call again to get its first result.",
            call.tool,
            IDEMPOTENCY_WINDOW.as_secs() / 60
        ))
    }

    /// Remembers a call that changed something, so a repeat with its key returns `result`.
    pub fn remember(&mut self, key: String, tool: &str, arguments: Value, result: Result<Value, String>, now: Instant) {
        self.prune(now);
        while self.calls.len() >= MAX_REMEMBERED_CALLS {
            self.calls.pop_front();
        }
        self.calls.push_back(Remembered { key, tool: tool.to_owned(), arguments, result, at: now });
    }
}

/// A request line, or why there isn't one.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    /// The text of one line, without its line end.
    Text(String),
    /// A line longer than [`MAX_REQUEST_BYTES`]: this many bytes were read and thrown away.
    TooLong(usize),
}

/// Reads one line from `reader`, keeping at most [`MAX_REQUEST_BYTES`] of it in memory: a longer line is read to
/// its end and dropped, so a client that never sends a newline can't make the server grow without bound. `None` at
/// the end of the input.
pub fn read_request_line(reader: &mut impl BufRead) -> io::Result<Option<Line>> {
    read_line_up_to(reader, MAX_REQUEST_BYTES)
}

fn read_line_up_to(reader: &mut impl BufRead, max: usize) -> io::Result<Option<Line>> {
    let mut bytes: Vec<u8> = Vec::new();
    let mut seen = 0usize;
    let mut is_dropping = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if seen == 0 {
                return Ok(None);
            }
            break;
        }
        let (chunk, has_line_end) = match available.iter().position(|byte| *byte == b'\n') {
            Some(end) => (&available[..end], true),
            None => (available, false),
        };
        seen += chunk.len();
        if !is_dropping && seen <= max {
            bytes.extend_from_slice(chunk);
        } else if !is_dropping {
            is_dropping = true;
            bytes = Vec::new();
        }
        let used = chunk.len() + usize::from(has_line_end);
        reader.consume(used);
        if has_line_end {
            break;
        }
    }
    if is_dropping {
        return Ok(Some(Line::TooLong(seen)));
    }
    Ok(Some(Line::Text(String::from_utf8_lossy(&bytes).into_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn a_minute_window_refuses_past_its_maximum_and_says_how_long_to_wait() {
        let start = Instant::now();
        let mut window = MinuteWindow::default();
        for second in 0..3 {
            assert!(window.room(3, after(start, second)).is_ok());
            window.record(after(start, second));
        }
        let wait = window.room(3, after(start, 10)).unwrap_err();
        assert_eq!(wait, Duration::from_secs(50), "the first event turns a minute old at second 60");
        assert!(window.room(3, after(start, 60)).is_ok(), "one place is free again");
        window.record(after(start, 60));
        assert!(window.room(3, after(start, 60)).is_err());
        assert!(window.room(3, after(start, 200)).is_ok(), "everything is older than a minute");
    }

    #[test]
    fn a_refusal_names_the_limit_and_the_wait() {
        let text = rate_refusal("changes", 300, Duration::from_millis(4_200));
        assert!(text.contains("300 changes per minute") && text.contains("Wait 5 s"), "{text}");
    }

    #[test]
    fn a_list_over_the_cap_is_refused_with_its_path_and_a_list_at_the_cap_is_not() {
        let at_cap = vec![0; MAX_LIST_LEN];
        assert!(check_arguments(&json!({ "ids": at_cap })).is_ok());
        let over_cap = vec![0; MAX_LIST_LEN + 1];
        let refused = check_arguments(&json!({ "items": [{ "points": over_cap }] })).unwrap_err();
        assert!(refused.starts_with("arguments.items[0].points has more than 10000"), "{refused}");
        assert!(check_arguments(&json!(null)).is_ok());
    }

    #[test]
    fn the_key_is_taken_out_of_the_arguments_and_bad_keys_are_refused() {
        let mut arguments = json!({ "board": 1, "idempotency_key": "build-1" });
        assert_eq!(take_key(&mut arguments), Ok(Some("build-1".to_owned())));
        assert_eq!(arguments, json!({ "board": 1 }));
        assert_eq!(take_key(&mut arguments), Ok(None));
        assert_eq!(take_key(&mut json!({ "idempotency_key": null })), Ok(None));
        assert!(take_key(&mut json!({ "idempotency_key": "" })).is_err());
        assert!(take_key(&mut json!({ "idempotency_key": 7 })).is_err());
        assert!(take_key(&mut json!({ "idempotency_key": "é".repeat(MAX_KEY_CHARS + 1) })).is_err());
        assert!(take_key(&mut json!({ "idempotency_key": "é".repeat(MAX_KEY_CHARS) })).is_ok());
        assert_eq!(take_key(&mut json!([1, 2])), Ok(None));
    }

    #[test]
    fn a_key_returns_the_first_result_for_the_same_call_and_refuses_another_call() {
        let now = Instant::now();
        let mut replays = Replays::default();
        let arguments = json!({ "board": 1 });
        assert_eq!(replays.check("k", "items_create", &arguments, now), Ok(KeyMatch::New));
        replays.remember("k".into(), "items_create", arguments.clone(), Ok(json!({ "items": [5] })), now);
        let same = replays.check("k", "items_create", &arguments, after(now, 30));
        assert_eq!(same, Ok(KeyMatch::Same(Ok(json!({ "items": [5] })))));
        let other_arguments = replays.check("k", "items_create", &json!({ "board": 2 }), now).unwrap_err();
        assert!(other_arguments.contains("already used for items_create"), "{other_arguments}");
        assert!(replays.check("k", "items_delete", &arguments, now).is_err());
        assert_eq!(replays.check("k", "items_create", &arguments, after(now, 11 * 60)), Ok(KeyMatch::New));
    }

    #[test]
    fn only_the_newest_results_are_remembered() {
        let now = Instant::now();
        let mut replays = Replays::default();
        for number in 0..MAX_REMEMBERED_CALLS + 5 {
            replays.remember(format!("k{number}"), "tool", json!({}), Ok(json!({})), now);
        }
        assert_eq!(replays.calls.len(), MAX_REMEMBERED_CALLS);
        assert_eq!(replays.check("k0", "tool", &json!({}), now), Ok(KeyMatch::New), "the oldest was dropped");
        assert!(matches!(replays.check("k260", "tool", &json!({}), now), Ok(KeyMatch::Same(_))));
    }

    #[test]
    fn a_long_line_is_dropped_whole_and_the_next_line_is_still_read() {
        let mut input: &[u8] = b"short\n0123456789ABCDEF\nlast";
        assert_eq!(read_line_up_to(&mut input, 10).unwrap(), Some(Line::Text("short".into())));
        assert_eq!(read_line_up_to(&mut input, 10).unwrap(), Some(Line::TooLong(16)));
        assert_eq!(read_line_up_to(&mut input, 10).unwrap(), Some(Line::Text("last".into())));
        assert_eq!(read_line_up_to(&mut input, 10).unwrap(), None);
    }

    #[test]
    fn a_line_exactly_at_the_cap_is_kept_and_bad_utf8_is_replaced_not_fatal() {
        let mut input: &[u8] = b"0123456789\n\xff\xfe\n\n";
        assert_eq!(read_line_up_to(&mut input, 10).unwrap(), Some(Line::Text("0123456789".into())));
        assert_eq!(read_line_up_to(&mut input, 10).unwrap(), Some(Line::Text("\u{fffd}\u{fffd}".into())));
        assert_eq!(read_line_up_to(&mut input, 10).unwrap(), Some(Line::Text(String::new())));
    }

    #[test]
    fn a_long_line_split_over_many_small_reads_is_still_counted() {
        let long = [b'a'; 100];
        let mut reader = io::BufReader::with_capacity(7, &long[..]);
        assert_eq!(read_line_up_to(&mut reader, 50).unwrap(), Some(Line::TooLong(100)));
    }

    #[test]
    fn limits_from_the_environment_ignore_nonsense() {
        // Reading the process environment, so only the shape is checked: defaults when nothing is set.
        let limits = Limits::from_env();
        assert!(limits.calls_per_minute > 0 && limits.changes_per_minute > 0);
    }
}
