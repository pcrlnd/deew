//! Minimal renderer for the `rich`-style markup used by the Python version
//! (`[bold cyan]text[/bold cyan]`, `[color(231) on red]`, `\[escaped]`).

use std::io::IsTerminal;
use std::sync::OnceLock;
use unicode_width::UnicodeWidthStr;

const RESET: &str = "\x1b[0m";
const COLORS: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

/// Parse a single color word (`red` or `color(N)`) into its palette form.
fn parse_color(word: &str, base: u32) -> Option<String> {
    // bright blue marks what uses dee_shim
    if word == "bright_blue" {
        return Some((base + 64).to_string());
    }
    if let Some(i) = COLORS.iter().position(|c| *c == word) {
        return Some((base + i as u32).to_string());
    }
    let n: u8 = word
        .strip_prefix("color(")?
        .strip_suffix(')')?
        .parse()
        .ok()?;
    Some(format!("{};5;{n}", base + 8))
}

fn attribute(word: &str) -> Option<u32> {
    Some(match word {
        "bold" => 1,
        "dim" => 2,
        "italic" => 3,
        "underline" => 4,
        _ => return None,
    })
}

/// Turn the text of a tag (without brackets) into an SGR parameter string,
/// or `None` if it is not a valid style.
fn parse_style(text: &str) -> Option<String> {
    let mut words = text.split(' ');
    let mut codes = Vec::new();
    while let Some(word) = words.next() {
        let code = match word {
            "not" => match attribute(words.next()?)? {
                1 | 2 => "22".to_string(),
                n => (n + 20).to_string(),
            },
            "on" => parse_color(words.next()?, 40)?,
            _ => match attribute(word) {
                Some(n) => n.to_string(),
                None => parse_color(word, 30)?,
            },
        };
        codes.push(code);
    }
    Some(codes.join(";"))
}

/// One lexical element of a markup string.
pub(crate) enum Token<'a> {
    /// Literal text (escapes already resolved to their literal form).
    Text(&'a str),
    /// A valid opening tag: its text and SGR parameters.
    Open(&'a str, String),
    /// A valid closing tag: the text after `/` (empty for `[/]`).
    Close(&'a str),
}

/// The single markup grammar shared by `render` and `balanced`.
pub(crate) fn tokens(s: &str) -> impl Iterator<Item = Token<'_>> {
    let mut rest = s;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        if !rest.starts_with(['[', '\\']) {
            let pos = rest.find(['[', '\\']).unwrap_or(rest.len());
            let (text, tail) = rest.split_at(pos);
            rest = tail;
            return Some(Token::Text(text));
        }
        if let Some(r) = rest.strip_prefix("\\[") {
            let text = &rest[1..2];
            rest = r;
            return Some(Token::Text(text));
        }
        if rest.starts_with('\\') {
            let text = &rest[..1];
            rest = &rest[1..];
            return Some(Token::Text(text));
        }
        if let Some(end) = rest.find(']') {
            let inner = &rest[1..end];
            if let Some(closing) = inner.strip_prefix('/') {
                if closing.is_empty() || parse_style(closing).is_some() {
                    rest = &rest[end + 1..];
                    return Some(Token::Close(closing));
                }
            } else if let Some(codes) = parse_style(inner) {
                rest = &rest[end + 1..];
                return Some(Token::Open(inner, codes));
            }
        }
        let text = &rest[..1];
        rest = &rest[1..];
        Some(Token::Text(text))
    })
}

/// Pop the tag matching `closing`, or the most recent one if none matches.
fn close_tag<T>(stack: &mut Vec<(&str, T)>, closing: &str) {
    let idx = stack
        .iter()
        .rposition(|(t, _)| *t == closing)
        .or(stack.len().checked_sub(1));
    if let Some(i) = idx {
        stack.remove(i);
    }
}

pub fn render(s: &str, color: bool) -> String {
    let mut out = String::with_capacity(s.len());
    // (tag text, SGR parameters) of the currently open tags.
    let mut stack: Vec<(&str, String)> = Vec::new();
    let mut emitted = false;
    // Set after a line break while a style is open: the style has to be
    // re-applied before the next visible text on the new line.
    let mut pending = false;

    let restyle = |out: &mut String, stack: &[(&str, String)]| {
        if color {
            out.push_str(RESET);
            for (_, codes) in stack {
                out.push_str(&format!("\x1b[{codes}m"));
            }
        }
    };

    for token in tokens(s) {
        match token {
            Token::Text(text) if !color || stack.is_empty() => out.push_str(text),
            Token::Text(text) => {
                // Every line must end with default attributes, otherwise
                // some terminals (ConPTY) pad it with styled spaces.
                for piece in text.split_inclusive('\n') {
                    let line = piece.strip_suffix('\n');
                    let body = line.unwrap_or(piece);
                    let body = body.strip_suffix('\r').unwrap_or(body);
                    if !body.is_empty() {
                        if pending {
                            for (_, codes) in &stack {
                                out.push_str(&format!("\x1b[{codes}m"));
                            }
                            pending = false;
                        }
                        out.push_str(body);
                    }
                    if line.is_some() {
                        if !pending {
                            out.push_str(RESET);
                        }
                        out.push_str(&piece[body.len()..]);
                        pending = true;
                    }
                }
            }
            Token::Open(tag, codes) => {
                stack.push((tag, codes));
                restyle(&mut out, &stack);
                pending = false;
                emitted = true;
            }
            Token::Close(closing) => {
                close_tag(&mut stack, closing);
                restyle(&mut out, &stack);
                pending = false;
                emitted = true;
            }
        }
    }
    if color && emitted {
        out.push_str(RESET);
    }
    out
}

/// Return `s` with a `[/]` appended for every tag still open at its end, so
/// that styles cannot leak out of a fragment embedded in a larger string.
pub fn balanced(s: &str) -> String {
    let mut stack: Vec<(&str, ())> = Vec::new();
    for token in tokens(s) {
        match token {
            Token::Text(_) => {}
            Token::Open(tag, _) => stack.push((tag, ())),
            Token::Close(closing) => close_tag(&mut stack, closing),
        }
    }
    let mut out = s.to_string();
    out.push_str(&"[/]".repeat(stack.len()));
    out
}

pub fn strip(s: &str) -> String {
    render(s, false)
}

pub fn visible_width(s: &str) -> usize {
    strip(s).width()
}

fn no_color_env() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty())
}

/// Lets the terminal interpret the escape codes. On Windows the classic
/// console (conhost, used by a plain cmd.exe) shows them as text unless
/// virtual terminal processing is switched on; `console` does that and
/// returns false where it cannot (old Windows 10 builds), so those get
/// plain text. Other platforms need nothing.
fn enable_ansi() -> bool {
    #[cfg(windows)]
    return console::Term::stdout().features().colors_supported();
    #[cfg(not(windows))]
    true
}

pub fn color_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::io::stdout().is_terminal() && !no_color_env() && enable_ansi())
}

#[macro_export]
macro_rules! rprintln {
    ($($arg:tt)*) => {
        println!("{}", $crate::markup::render(&format!($($arg)*), $crate::markup::color_enabled()))
    };
}

#[macro_export]
macro_rules! rprint {
    ($($arg:tt)*) => {
        print!("{}", $crate::markup::render(&format!($($arg)*), $crate::markup::color_enabled()))
    };
}
