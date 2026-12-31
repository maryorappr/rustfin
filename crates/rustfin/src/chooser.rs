//! The file chooser, with its otherwise silent failures made visible.
//!
//! `rfd` returns `None` both for cancellation and for failure, and describes the
//! failure only through the `log` crate. This module listens for that report.

use std::cell::RefCell;
use std::path::PathBuf;

/// Start of the error `rfd` logs when its last resort, zenity, cannot be used:
/// it is missing, or returned a path that is not UTF-8.
const ZENITY_FAILURE: &str = "Failed to pick file with zenity";

thread_local! {
    // `rfd` logs on the thread that called it.
    static FAILURE: RefCell<Option<String>> = const { RefCell::new(None) };
}

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn && metadata.target().starts_with("rfd")
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = record.args().to_string();
        eprintln!("rustfin: file chooser: {message}");
        // Portal errors are not recorded: zenity may still succeed after them.
        if message.starts_with(ZENITY_FAILURE) {
            FAILURE.set(Some(message));
        }
    }

    fn flush(&self) {}
}

pub fn init_logging() {
    // Fails only if a logger is already installed.
    if log::set_logger(&Logger).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

/// Blocks until the dialog closes. `Ok(None)` means nothing was chosen.
pub fn pick_file(dialog: rfd::FileDialog) -> Result<Option<PathBuf>, String> {
    FAILURE.take();
    outcome(dialog.pick_file())
}

fn outcome(file: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    match (file, FAILURE.take()) {
        (None, Some(failure)) => Err(failure),
        (file, _) => Ok(file),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Log;

    fn log_error(message: &str) {
        Logger.log(
            &log::Record::builder()
                .level(log::Level::Error)
                .target("rfd::backend")
                .args(format_args!("{message}"))
                .build(),
        );
    }

    #[test]
    fn only_a_zenity_failure_turns_no_choice_into_an_error() {
        log_error("OpenFile failed: no portal");
        assert_eq!(outcome(None), Ok(None));

        log_error("Failed to pick file with zenity: not found");
        assert!(outcome(None).is_err());
        assert_eq!(outcome(None), Ok(None)); // Reported once.
    }
}
