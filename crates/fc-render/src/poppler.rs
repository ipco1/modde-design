//! Poppler's command-line tools, the one place that runs them: `pdftotext` (a PDF's text), `pdfinfo` (its page
//! count) and `pdftoppm` (a page as a PNG). The app's PDF previews and "Import text as a page" / "Add pages as
//! images", and the MCP server's `document_import` and `file_read_text`, all call these functions, so a PDF reads
//! the same everywhere.
//!
//! The tools are found on `PATH` and are optional: without them every function returns an error that says to
//! install poppler. A PDF is outside data, so each run has a size cap on what it may print and a time limit; a
//! tool that hangs or prints without end is stopped instead of freezing a worker or the server.

use std::ffi::OsString;
use std::io::Read;
use std::ops::RangeInclusive;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

/// Longest a poppler tool may run before it is killed.
// ponytail: 60 s. `pdftotext` reads 100+ pages a second and `pdftoppm` draws a page in well under a second, so
// only a broken or hostile PDF gets near this; raise it if a real book times out.
const RUN_TIMEOUT: Duration = Duration::from_secs(60);
/// Most bytes `pdftoppm` may print for one page (a PNG). A 1600 px page is 1–3 MB.
const MAX_PNG_BYTES: usize = 64 * 1024 * 1024;
/// Most bytes `pdfinfo` may print: its output is a few dozen short lines.
const MAX_INFO_BYTES: usize = 64 * 1024;
/// How often a running tool is checked for having finished.
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// The text of the PDF at `path` as `pdftotext` prints it (UTF-8, each page ended by a form feed). `pages` limits
/// it to those pages (from 1). Output past `max_bytes` is not read: at most `max_bytes + 1` bytes come back, so
/// a text longer than `max_bytes` is the caller's to refuse or cut. Blocking: runs on a worker.
pub fn text(path: &Path, pages: Option<RangeInclusive<u32>>, max_bytes: usize) -> Result<String, String> {
    let mut args: Vec<OsString> = vec!["-enc".into(), "UTF-8".into(), "-q".into()];
    if let Some(pages) = pages {
        args.extend(["-f".into(), pages.start().to_string().into(), "-l".into(), pages.end().to_string().into()]);
    }
    args.extend([operand(path), "-".into()]);
    let run = run("pdftotext", &args, max_bytes.saturating_add(1), RUN_TIMEOUT)
        .map_err(|error| error.explain("pdftotext", "read a PDF's text"))?;
    if !run.succeeded && run.stdout.is_empty() {
        return Err("pdftotext couldn't read it (a damaged or password-protected PDF?)".to_owned());
    }
    Ok(String::from_utf8_lossy(&run.stdout).into_owned())
}
/// How many pages `pdfinfo` counts in the PDF at `path`. Blocking: runs on a worker.
pub fn page_count(path: &Path) -> Result<u32, String> {
    let run = run("pdfinfo", &[operand(path)], MAX_INFO_BYTES, RUN_TIMEOUT)
        .map_err(|error| error.explain("pdfinfo", "count a PDF's pages"))?;
    parse_page_count(&String::from_utf8_lossy(&run.stdout))
        .ok_or_else(|| "pdfinfo couldn't read it (a damaged PDF?)".to_owned())
}

/// Page `page` (from 1) of the PDF at `path` as PNG bytes, its longest side `side` pixels, drawn by `pdftoppm`.
/// Blocking: runs on a worker.
pub fn page_png(path: &Path, page: u32, side: u32) -> Result<Vec<u8>, String> {
    let page_number = page.to_string();
    // With no output name, pdftoppm writes the PNG to stdout.
    let args: Vec<OsString> = vec![
        "-f".into(),
        page_number.clone().into(),
        "-l".into(),
        page_number.into(),
        "-png".into(),
        "-scale-to".into(),
        side.to_string().into(),
        operand(path),
    ];
    // One byte more than the cap, so a PNG that was cut can be told from one that fits exactly.
    let run = run("pdftoppm", &args, MAX_PNG_BYTES + 1, RUN_TIMEOUT)
        .map_err(|error| error.explain("pdftoppm", "draw a PDF's pages"))?;
    if run.stdout.len() > MAX_PNG_BYTES {
        return Err(format!("page {page} is drawn bigger than {} MB; ask for a smaller side", MAX_PNG_BYTES >> 20));
    }
    if !run.succeeded {
        return Err(format!("pdftoppm couldn't draw page {page} (a damaged or password-protected PDF?)"));
    }
    if run.stdout.is_empty() {
        return Err(format!("pdftoppm drew nothing for page {page}"));
    }
    Ok(run.stdout)
}

/// The `Pages:` line of `pdfinfo`'s output.
fn parse_page_count(info: &str) -> Option<u32> {
    let line = info.lines().find_map(|line| line.strip_prefix("Pages:"))?;
    line.trim().parse().ok().filter(|count| *count > 0)
}

/// `path` as a command-line operand: a relative path that starts with `-` would be read as an option, so it gets
/// a `./` in front. (Paths from an agent are outside data.)
pub(crate) fn operand(path: &Path) -> OsString {
    if path.as_os_str().to_string_lossy().starts_with('-') {
        return Path::new(".").join(path).into_os_string();
    }
    path.as_os_str().to_owned()
}

/// What a finished run left behind.
pub(crate) struct Run {
    /// At most the cap's worth of what the tool printed.
    pub(crate) stdout: Vec<u8>,
    /// Whether the tool ended with a success status. A tool stopped for printing past the cap does not count.
    pub(crate) succeeded: bool,
}

/// Why a tool did not run to its end.
pub(crate) enum RunError {
    /// The program could not be started (not installed, not allowed).
    Start(std::io::Error),
    /// It ran longer than the time limit and was killed.
    TimedOut,
    Io(std::io::Error),
}

impl RunError {
    /// A message for the user or the agent: what failed, and to install poppler when it is missing.
    fn explain(&self, program: &str, purpose: &str) -> String {
        match self {
            RunError::Start(error) => format!("can't run {program} (install poppler to {purpose}): {error}"),
            RunError::TimedOut => format!("{program} took too long and was stopped (a damaged or huge PDF?)"),
            RunError::Io(error) => format!("{program}: {error}"),
        }
    }
}

/// Runs `program` with `args`, reading at most `max_stdout` bytes of its output, and kills it when it prints more
/// than that or runs past `timeout`. The one place that runs an outside tool with those limits: the video poster
/// frames (`poster.rs`) use it too.
pub(crate) fn run(
    program: impl AsRef<std::ffi::OsStr>,
    args: &[OsString],
    max_stdout: usize,
    timeout: Duration,
) -> Result<Run, RunError> {
    let mut child = fc_core::bundled::hidden(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(RunError::Start)?;
    let Some(stdout) = child.stdout.take() else {
        return Err(stop(&mut child, RunError::Io(std::io::Error::other("no output pipe"))));
    };
    let cap = max_stdout as u64;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.take(cap).read_to_end(&mut bytes).map(|_| bytes)
    });
    let mut reader = Some(reader);
    let mut printed: Option<Vec<u8>> = None;
    let mut was_cut = false;
    let deadline = Instant::now() + timeout;
    let status = loop {
        // The reader ends at the cap or at the end of the output. Past the cap the tool has more to print, so it
        // is stopped instead of waited for.
        if let Some(handle) = reader.take_if(|handle| handle.is_finished()) {
            let bytes = match join_reader(handle) {
                Ok(bytes) => bytes,
                Err(error) => return Err(stop(&mut child, error)),
            };
            was_cut = bytes.len() as u64 >= cap;
            printed = Some(bytes);
            if was_cut {
                // A tool that already ended can't be killed; either way it stops.
                let _ = child.kill();
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => return Err(stop(&mut child, RunError::Io(error))),
        }
        if Instant::now() >= deadline {
            return Err(stop(&mut child, RunError::TimedOut));
        }
        std::thread::sleep(POLL_INTERVAL);
    };
    let stdout = match (printed, reader) {
        (Some(bytes), _) => bytes,
        (None, Some(handle)) => join_reader(handle)?,
        (None, None) => Vec::new(),
    };
    // A tool killed at the cap ends with a failure status, but what it printed is what was asked for.
    Ok(Run { stdout, succeeded: status.success() || was_cut })
}

/// What the output reader read.
fn join_reader(handle: std::thread::JoinHandle<std::io::Result<Vec<u8>>>) -> Result<Vec<u8>, RunError> {
    match handle.join() {
        Ok(read) => read.map_err(RunError::Io),
        Err(_) => Err(RunError::Io(std::io::Error::other("the output reader stopped"))),
    }
}
/// Kills and reaps `child`, and hands back `error`.
fn stop(child: &mut std::process::Child, error: RunError) -> RunError {
    // A process that already ended can't be killed; either way it is gone after the wait.
    let _ = child.kill();
    let _ = child.wait();
    error
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_count_comes_from_the_pages_line() {
        let info = "Title:           Pitch\nPages:           12\nEncrypted:       no\n";
        assert_eq!(parse_page_count(info), Some(12));
        assert_eq!(parse_page_count("Pages: 0"), None);
        assert_eq!(parse_page_count("Syntax Error"), None);
    }

    #[test]
    fn a_path_starting_with_a_dash_is_never_read_as_an_option() {
        assert_eq!(operand(Path::new("-opw")), Path::new(".").join("-opw").into_os_string());
        assert_eq!(operand(Path::new("/tmp/-a.pdf")), OsString::from("/tmp/-a.pdf"));
        assert_eq!(operand(Path::new("notes.pdf")), OsString::from("notes.pdf"));
    }

    #[test]
    fn a_missing_tool_says_to_install_poppler() {
        let error = run("fc-no-such-poppler-tool", &[], 10, RUN_TIMEOUT).err().expect("must not start");
        let message = error.explain("pdftotext", "read a PDF's text");
        assert!(message.starts_with("can't run pdftotext (install poppler to read a PDF's text)"), "{message}");
    }

    #[cfg(unix)]
    #[test]
    fn a_tool_that_prints_past_the_cap_is_stopped_and_what_it_printed_is_kept() {
        let args: Vec<OsString> = vec!["-c".into(), "yes".into()];
        let run = run("sh", &args, 1000, RUN_TIMEOUT).ok().expect("runs");
        assert_eq!(run.stdout.len(), 1000);
        assert!(run.succeeded);
    }

    #[cfg(unix)]
    #[test]
    fn a_tool_that_hangs_is_killed_at_the_time_limit() {
        let args: Vec<OsString> = vec!["-c".into(), "sleep 30".into()];
        let started = Instant::now();
        let outcome = run("sh", &args, 1000, Duration::from_millis(150));
        assert!(matches!(outcome, Err(RunError::TimedOut)));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_tool_reports_its_status_and_output() {
        let args: Vec<OsString> = vec!["-c".into(), "echo partial; exit 3".into()];
        let run = run("sh", &args, 1000, RUN_TIMEOUT).ok().expect("runs");
        assert_eq!(run.stdout, b"partial\n");
        assert!(!run.succeeded);
    }

    #[test]
    fn a_pdf_that_does_not_exist_is_an_error_not_a_panic() {
        let missing = Path::new("/nonexistent/fc-poppler-test.pdf");
        // Without poppler installed this is the "install poppler" error; with it, a read error. Either way an Err.
        assert!(text(missing, None, 1000).is_err());
        assert!(page_count(missing).is_err());
        assert!(page_png(missing, 1, 64).is_err());
    }
}
