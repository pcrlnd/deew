//! Error reporting: port of the Python `print_exit`.

use crate::data::ErrorKind;
use crate::rprintln;

/// Escape `[` so arbitrary text is never parsed as markup.
pub fn escape(s: &str) -> String {
    s.replace('[', "\\[")
}

/// Print `ERROR: <markup>` to stdout and exit with status 1.
pub fn error_line(markup: &str) -> ! {
    crate::events::error(&crate::markup::strip(markup));
    rprintln!("[color(231) on red]ERROR:[/color(231) on red] {}", markup);
    std::process::exit(1);
}

/// Build the message for `kind`, substituting `insert` for the placeholder.
pub fn format_error(kind: ErrorKind, insert: Option<&str>) -> String {
    let message = kind.message();
    match insert {
        Some(insert) if !insert.is_empty() && message.contains('🤠') => {
            let mut parts = message.split('🤠');
            let before = parts.next().unwrap_or("");
            let after = parts.next().unwrap_or("");
            format!("{before}{insert}{after}")
        }
        _ => message.to_string(),
    }
}

/// Exactly the Python `print_exit`: print the error message and exit with 1.
pub fn print_exit(kind: ErrorKind, insert: Option<&str>) -> ! {
    error_line(&format_error(kind, insert))
}
