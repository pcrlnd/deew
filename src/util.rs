//! Pure helpers ported from the Python implementation. Behaviour (including
//! quirks) deliberately mirrors Python.

use regex::Regex;
use std::sync::LazyLock;

/// Python's `min(max(v, lo), hi)`; unlike `f64::clamp` it never panics.
pub fn clamp_f(v: f64, lo: f64, hi: f64) -> f64 {
    v.max(lo).min(hi)
}

pub fn clamp_i(v: i64, lo: i64, hi: i64) -> i64 {
    v.max(lo).min(hi)
}

/// How DEE gated the loudness measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gating {
    Dialogue,
    Level,
}

impl Gating {
    pub fn parse(text: &str) -> Option<Gating> {
        match text {
            "dialogue" => Some(Gating::Dialogue),
            "level" => Some(Gating::Level),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Gating::Dialogue => "dialogue",
            Gating::Level => "level",
        }
    }
}

/// A measured loudness with what DEE reported next to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    /// Rounded and clamped to -31..0.
    pub db: i64,
    pub gating: Option<Gating>,
    /// Share of speech in percent, rounded; `None` if DEE did not measure it.
    pub speech: Option<i64>,
    /// Program loudness in tenths of LKFS (`-189` is -18.9).
    pub program: Option<i64>,
    /// Loudness range in tenths of LU.
    pub lra: Option<i64>,
    /// True peak in tenths of dBTP.
    pub true_peak: Option<i64>,
}

/// `-18.9` for -189.
pub fn tenths_text(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{}.{}", value.abs() / 10, value.abs() % 10)
}

impl Level {
    /// A bare loudness (also a dialnorm that was given, not measured).
    pub fn new(db: i64) -> Level {
        Level {
            db,
            gating: None,
            speech: None,
            program: None,
            lra: None,
            true_peak: None,
        }
    }

    /// `-20 dB, dialogue-gated, 37% speech, program -18.9 LKFS, LRA 13.1 LU,
    /// true peak -4.9 dBTP`
    pub fn text(&self) -> String {
        let mut text = format!("{} dB", self.db);
        if let Some(gating) = self.gating {
            text.push_str(&format!(", {}-gated", gating.name()));
        }
        if let Some(speech) = self.speech {
            text.push_str(&format!(", {speech}% speech"));
        }
        if let Some(program) = self.program
            && self.gating == Some(Gating::Dialogue)
        {
            text.push_str(&format!(", program {} LKFS", tenths_text(program)));
        }
        if let Some(lra) = self.lra {
            text.push_str(&format!(", LRA {} LU", tenths_text(lra)));
        }
        if let Some(peak) = self.true_peak {
            text.push_str(&format!(", true peak {} dBTP", tenths_text(peak)));
        }
        text
    }
}

/// Value of `allowed` closest to `value`; the first one wins on ties.
pub fn find_closest_allowed(value: i64, allowed: &[u32]) -> u32 {
    *allowed
        .iter()
        .min_by_key(|&&a| (i64::from(a) - value).abs())
        .expect("allowed bitrate list is empty")
}

/// Byte offset where the file name starts (`os.path.split(path)[1]`). With
/// `windows` (`ntpath`) both `/` and `\` separate, and a leading drive
/// (`C:`) is not part of the name.
fn name_start(path: &str, windows: bool) -> usize {
    let is_sep = |c: char| c == '/' || (windows && c == '\\');
    let drive = if windows && path.as_bytes().get(1) == Some(&b':') {
        2
    } else {
        0
    };
    path[drive..].rfind(is_sep).map_or(drive, |i| drive + i + 1)
}

/// `os.path.basename` of this platform.
pub fn file_name(path: &str) -> &str {
    &path[name_start(path, cfg!(windows))..]
}

/// `os.path.splitext(...)[0]` followed by `os.path.basename`.
fn stem_basename(path: &str, windows: bool) -> &str {
    let sep = name_start(path, windows);
    let stem_end = match path.rfind('.') {
        // Leading dots of the file name do not start an extension.
        Some(dot) if dot >= sep && path[sep..dot].chars().any(|c| c != '.') => dot,
        _ => path.len(),
    };
    &path[sep..stem_end]
}

static DELAY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" ?DELAY [-|+]?[0-9]+m?s").expect("valid regex"));

/// The file name of `path` without extension, and without the DELAY tag if
/// `stripdelay` (what `basename` gives, minus the extension).
pub fn file_stem(path: &str, stripdelay: bool) -> String {
    let stem = stem_basename(path, cfg!(windows));
    if stripdelay {
        DELAY_RE.replace_all(stem, "").into_owned()
    } else {
        stem.to_string()
    }
}

pub fn basename(path: &str, ext: &str, quote: bool, sanitize: bool, stripdelay: bool) -> String {
    basename_for(path, ext, quote, sanitize, stripdelay, cfg!(windows))
}

fn basename_for(
    path: &str,
    ext: &str,
    quote: bool,
    sanitize: bool,
    stripdelay: bool,
    windows: bool,
) -> String {
    let mut name = format!("{}.{ext}", stem_basename(path, windows));
    if stripdelay {
        name = DELAY_RE.replace_all(&name, "").into_owned();
    }
    if sanitize {
        name = name.replace(' ', "_");
    }
    if quote {
        name = format!("\"{name}\"");
    }
    name
}

fn version_parts(v: &str) -> Vec<u64> {
    v.split('.')
        .map(|c| {
            let digits: String = c.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().unwrap_or(0)
        })
        .collect()
}

fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (version_parts(a), version_parts(b));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a.cmp(&b)
}

pub fn version_lt(a: &str, b: &str) -> bool {
    version_cmp(a, b).is_lt()
}

/// Python's `str(timedelta(seconds=x))`, including its float handling:
/// the fractional microseconds are rounded half-to-even on the total.
pub fn python_timedelta_str(seconds: f64) -> String {
    let whole = seconds.trunc();
    let micro = (seconds - whole) * 1e6;
    let micro_whole = micro.trunc();
    let leftover = micro - micro_whole;
    let mut us = whole as i128 * 1_000_000 + micro_whole as i128;
    let mut rounded = leftover.round();
    if (rounded - leftover).abs() == 0.5 {
        let odd = (us & 1) as f64;
        rounded = 2.0 * ((leftover + odd) / 2.0).round() - odd;
    }
    us += rounded as i128;

    let (secs, micros) = (us / 1_000_000, us % 1_000_000);
    let (days, secs) = (secs / 86_400, secs % 86_400);
    let mut s = String::new();
    if days != 0 {
        let plural = if days == 1 { "" } else { "s" };
        s.push_str(&format!("{days} day{plural}, "));
    }
    s.push_str(&format!(
        "{}:{:02}:{:02}",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    ));
    if micros != 0 {
        s.push_str(&format!(".{micros:06}"));
    }
    s
}

/// Python's `f'{v:g}'`.
pub fn format_g(v: f64) -> String {
    if !v.is_finite() {
        return py_non_finite(v);
    }
    // Format with 6 significant digits first to learn the (rounded) exponent.
    let sci = format!("{v:.5e}");
    let (mantissa, exp) = sci.split_once('e').expect("exponent present");
    let exp: i32 = exp.parse().expect("valid exponent");
    let strip = |s: &str| {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            s.to_string()
        }
    };
    if (-4..6).contains(&exp) {
        strip(&format!("{v:.*}", (5 - exp) as usize))
    } else {
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", strip(mantissa), exp.abs())
    }
}

fn py_non_finite(v: f64) -> String {
    match (v.is_nan(), v.is_sign_negative()) {
        (true, _) => "nan".into(),
        (_, true) => "-inf".into(),
        _ => "inf".into(),
    }
}

/// Python's `format(v, f'.{prec}f')`.
fn format_fixed(v: f64, prec: usize) -> String {
    if v.is_finite() {
        format!("{v:.prec$}")
    } else {
        py_non_finite(v)
    }
}

/// Python's list repr for integers: `[48000, 44100]`.
pub fn py_int_list(v: &[i64]) -> String {
    let items: Vec<String> = v.iter().map(i64::to_string).collect();
    format!("[{}]", items.join(", "))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelayMode {
    PrependSilenceDuration,
    Start,
}

/// Python's `re.sub(r'[^0-9\.]', '', s)`.
fn digits_and_dots(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect()
}

/// Python's `float(s)` as far as it matters here (surrounding whitespace is
/// allowed; underscore digit separators are not supported).
fn py_float(s: &str) -> Result<f64, ()> {
    s.trim().parse().map_err(|_| ())
}

/// Port of `convert_delay_to_ms`: returns `(delay_print, delay_xml, mode)`.
/// Every input Python rejects (`print_exit('delay')`) or crashes on
/// (`ValueError`, `ZeroDivisionError`, ...) gives `Err`.
pub fn convert_delay_to_ms(inp: &str, compensate: u32) -> Result<(String, String, DelayMode), ()> {
    if !inp.starts_with(['-', '+']) {
        return Err(());
    }
    let inp = inp.replace(',', ".");
    let negative = inp.starts_with('-');

    let mut delay = if let Some((frames, fps)) = inp.split_once('@') {
        // `fps` is everything up to a possible second '@' (Python's split()[1]).
        let fps = fps.split('@').next().unwrap_or_default();
        let frames = py_float(&digits_and_dots(frames))?;
        if !frames.is_finite() {
            return Err(());
        }
        let frame = frames.round_ties_even();
        if frame == 0.0 {
            return Err(());
        }
        let fps = match fps {
            "ntsc" => 24000.0 / 1001.0,
            "pal" => 25.0,
            _ => match fps.split_once('/') {
                Some((dividend, divisor)) => {
                    let divisor = divisor.split('/').next().unwrap_or_default();
                    let (dividend, divisor) = (digits_and_dots(dividend), digits_and_dots(divisor));
                    if dividend.is_empty() || divisor.is_empty() {
                        return Err(());
                    }
                    let divisor = py_float(&divisor)?;
                    if divisor == 0.0 {
                        return Err(());
                    }
                    py_float(&dividend)? / divisor
                }
                None => py_float(fps)?,
            },
        };
        if fps == 0.0 {
            return Err(());
        }
        frame / fps * 1000.0
    } else {
        if !inp.ends_with('s') || inp.matches('.').count() >= 2 {
            return Err(());
        }
        let value = py_float(&digits_and_dots(&inp))?;
        if inp.ends_with("ms") {
            value
        } else {
            value * 1000.0
        }
    };

    // Python builds `float(f'-{delay}')`, which is a ValueError for a delay
    // that is already negative (e.g. a negative fps).
    if delay.is_sign_negative() && !delay.is_nan() {
        return Err(());
    }
    if negative {
        delay = -delay;
    }
    let delay_print = format!("{} ms", format_fixed(delay, 3));

    if compensate != 0 {
        delay -= f64::from(compensate) / 48.0; // samples at 48 kHz to ms
    }

    if delay < 0.0 {
        let secs = delay.abs() / 1000.0;
        // timedelta raises OverflowError beyond 999999999 days.
        if !secs.is_finite() || secs >= 999_999_999.0 * 86_400.0 {
            return Err(());
        }
        let mut xml = python_timedelta_str(secs);
        if !xml.contains('.') {
            xml.push_str(".0");
        }
        Ok((delay_print, xml, DelayMode::Start))
    } else {
        let xml = format_fixed(delay / 1000.0, 6);
        Ok((delay_print, xml, DelayMode::PrependSilenceDuration))
    }
}

/// Seconds of a Python `timedelta` string like `1 day, 3:46:40.005333`.
fn parse_timedelta(text: &str) -> Option<f64> {
    let (days, clock) = match text.split_once(", ") {
        Some((days, clock)) => (days.split(' ').next()?.parse::<f64>().ok()?, clock),
        None => (0.0, text),
    };
    let mut parts = clock.split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    Some(days * 86400.0 + hours * 3600.0 + minutes * 60.0 + seconds)
}

/// The delay as DEE takes it: how to apply it (`Start` trims the beginning,
/// `PrependSilenceDuration` adds silence) and for how many seconds (negative
/// zero for `-0ms` without compensation).
pub fn delay_seconds(inp: &str, compensate: u32) -> Result<(DelayMode, f64), ()> {
    let (_, text, mode) = convert_delay_to_ms(inp, compensate)?;
    let seconds = match mode {
        DelayMode::Start => parse_timedelta(&text).ok_or(())?,
        DelayMode::PrependSilenceDuration => text.parse::<f64>().map_err(|_| ())?,
    };
    if seconds.is_finite() {
        Ok((mode, seconds))
    } else {
        Err(())
    }
}

/// Decimal seconds with at most 6 decimals and no trailing zeros.
fn seconds_text(seconds: f64) -> String {
    let text = format_fixed(seconds, 6);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `--start S` or `--add-silence P:0` for a delay; empty if the (compensated)
/// delay is zero.
pub fn delay_options(inp: &str, compensate: u32) -> Result<Vec<String>, ()> {
    let (mode, seconds) = delay_seconds(inp, compensate)?;
    let text = seconds_text(seconds);
    if text == "0" || text == "-0" {
        return Ok(Vec::new());
    }
    Ok(match mode {
        DelayMode::Start => vec!["--start".to_string(), text],
        DelayMode::PrependSilenceDuration => vec!["--add-silence".to_string(), format!("{text}:0")],
    })
}

/// An argument as the shell of the platform needs it, for the command lines
/// that are printed (`-la`, deew-log.html).
pub fn shell_quote(arg: &str) -> String {
    shell_quote_for(arg, cfg!(windows))
}

/// `shell_quote` for a given style: `windows` is cmd (double quotes), else
/// a POSIX shell (single quotes).
fn shell_quote_for(arg: &str, windows: bool) -> String {
    if windows {
        // Paths are shown as they are: `\` and `:` are plain characters.
        let special = arg.is_empty()
            || arg
                .chars()
                .any(|c| c.is_whitespace() || "\"'`$&|;<>()*?!#~^%".contains(c));
        if special {
            format!("\"{}\"", arg.replace('"', "\\\""))
        } else {
            arg.to_string()
        }
    } else {
        let special = arg.is_empty()
            || arg
                .chars()
                .any(|c| c.is_whitespace() || "\"'`$&|;<>()*?!#~^%[]{}\\".contains(c));
        if special {
            format!("'{}'", arg.replace('\'', "'\\''"))
        } else {
            arg.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The tables below were generated by running the original Python
    // functions (see `scratchpad/gen_util_tests.py` in the task report).

    type DelayCase = (
        &'static str,
        u32,
        Option<(&'static str, &'static str, DelayMode)>,
    );

    #[rustfmt::skip]
    const DELAY_CASES: &[DelayCase] = &[
        ("+0ms", 256, Some(("0.000 ms", "0:00:00.005333", DelayMode::Start))),
        ("+0ms", 0, Some(("0.000 ms", "0.000000", DelayMode::PrependSilenceDuration))),
        ("-0ms", 256, Some(("-0.000 ms", "0:00:00.005333", DelayMode::Start))),
        ("-0ms", 0, Some(("-0.000 ms", "-0.000000", DelayMode::PrependSilenceDuration))),
        ("-5.1ms", 256, Some(("-5.100 ms", "0:00:00.010433", DelayMode::Start))),
        ("-5.1ms", 0, Some(("-5.100 ms", "0:00:00.005100", DelayMode::Start))),
        ("+5.1ms", 256, Some(("5.100 ms", "0:00:00.000233", DelayMode::Start))),
        ("+5.1ms", 0, Some(("5.100 ms", "0.005100", DelayMode::PrependSilenceDuration))),
        ("+1,52s", 256, Some(("1520.000 ms", "1.514667", DelayMode::PrependSilenceDuration))),
        ("+1,52s", 0, Some(("1520.000 ms", "1.520000", DelayMode::PrependSilenceDuration))),
        ("-1,52s", 256, Some(("-1520.000 ms", "0:00:01.525333", DelayMode::Start))),
        ("-1,52s", 0, Some(("-1520.000 ms", "0:00:01.520000", DelayMode::Start))),
        ("-24@pal", 256, Some(("-960.000 ms", "0:00:00.965333", DelayMode::Start))),
        ("-24@pal", 0, Some(("-960.000 ms", "0:00:00.960000", DelayMode::Start))),
        ("+10@24000/1001", 256, Some(("417.083 ms", "0.411750", DelayMode::PrependSilenceDuration))),
        ("+10@24000/1001", 0, Some(("417.083 ms", "0.417083", DelayMode::PrependSilenceDuration))),
        ("+3@ntsc", 256, Some(("125.125 ms", "0.119792", DelayMode::PrependSilenceDuration))),
        ("+3@ntsc", 0, Some(("125.125 ms", "0.125125", DelayMode::PrependSilenceDuration))),
        ("+100ms", 256, Some(("100.000 ms", "0.094667", DelayMode::PrependSilenceDuration))),
        ("+100ms", 0, Some(("100.000 ms", "0.100000", DelayMode::PrependSilenceDuration))),
        ("-100ms", 256, Some(("-100.000 ms", "0:00:00.105333", DelayMode::Start))),
        ("-100ms", 0, Some(("-100.000 ms", "0:00:00.100000", DelayMode::Start))),
        ("+2.5@25", 256, Some(("80.000 ms", "0.074667", DelayMode::PrependSilenceDuration))),
        ("+2.5@25", 0, Some(("80.000 ms", "0.080000", DelayMode::PrependSilenceDuration))),
        ("-3700s", 256, Some(("-3700000.000 ms", "1:01:40.005333", DelayMode::Start))),
        ("-3700s", 0, Some(("-3700000.000 ms", "1:01:40.0", DelayMode::Start))),
        ("+3.5@25", 256, Some(("160.000 ms", "0.154667", DelayMode::PrependSilenceDuration))),
        ("+3.5@25", 0, Some(("160.000 ms", "0.160000", DelayMode::PrependSilenceDuration))),
        ("+1000ms", 256, Some(("1000.000 ms", "0.994667", DelayMode::PrependSilenceDuration))),
        ("+1000ms", 0, Some(("1000.000 ms", "1.000000", DelayMode::PrependSilenceDuration))),
        ("-5ms", 256, Some(("-5.000 ms", "0:00:00.010333", DelayMode::Start))),
        ("-5ms", 0, Some(("-5.000 ms", "0:00:00.005000", DelayMode::Start))),
        ("+5.3333ms", 256, Some(("5.333 ms", "0:00:00.0", DelayMode::Start))),
        ("+5.3333ms", 0, Some(("5.333 ms", "0.005333", DelayMode::PrependSilenceDuration))),
        ("+5.34ms", 256, Some(("5.340 ms", "0.000007", DelayMode::PrependSilenceDuration))),
        ("+5.34ms", 0, Some(("5.340 ms", "0.005340", DelayMode::PrependSilenceDuration))),
        ("+0s", 256, Some(("0.000 ms", "0:00:00.005333", DelayMode::Start))),
        ("+0s", 0, Some(("0.000 ms", "0.000000", DelayMode::PrependSilenceDuration))),
        ("-0s", 256, Some(("-0.000 ms", "0:00:00.005333", DelayMode::Start))),
        ("-0s", 0, Some(("-0.000 ms", "-0.000000", DelayMode::PrependSilenceDuration))),
        ("-0.0s", 256, Some(("-0.000 ms", "0:00:00.005333", DelayMode::Start))),
        ("-0.0s", 0, Some(("-0.000 ms", "-0.000000", DelayMode::PrependSilenceDuration))),
        ("-86400s", 256, Some(("-86400000.000 ms", "1 day, 0:00:00.005333", DelayMode::Start))),
        ("-86400s", 0, Some(("-86400000.000 ms", "1 day, 0:00:00.0", DelayMode::Start))),
        ("-100000s", 256, Some(("-100000000.000 ms", "1 day, 3:46:40.005333", DelayMode::Start))),
        ("-100000s", 0, Some(("-100000000.000 ms", "1 day, 3:46:40.0", DelayMode::Start))),
        ("+1.5@23.976", 256, Some(("83.417 ms", "0.078083", DelayMode::PrependSilenceDuration))),
        ("+1.5@23.976", 0, Some(("83.417 ms", "0.083417", DelayMode::PrependSilenceDuration))),
        ("+7@30000/1001", 256, Some(("233.567 ms", "0.228233", DelayMode::PrependSilenceDuration))),
        ("+7@30000/1001", 0, Some(("233.567 ms", "0.233567", DelayMode::PrependSilenceDuration))),
        ("+24@24 ", 256, Some(("1000.000 ms", "0.994667", DelayMode::PrependSilenceDuration))),
        ("+24@24 ", 0, Some(("1000.000 ms", "1.000000", DelayMode::PrependSilenceDuration))),
        ("+10@25@3", 256, Some(("400.000 ms", "0.394667", DelayMode::PrependSilenceDuration))),
        ("+10@25@3", 0, Some(("400.000 ms", "0.400000", DelayMode::PrependSilenceDuration))),
        ("+1.4@25", 256, Some(("40.000 ms", "0.034667", DelayMode::PrependSilenceDuration))),
        ("+1.4@25", 0, Some(("40.000 ms", "0.040000", DelayMode::PrependSilenceDuration))),
        ("+0.4@25", 256, None),
        ("+0.4@25", 0, None),
        ("+1e3ms", 256, Some(("13.000 ms", "0.007667", DelayMode::PrependSilenceDuration))),
        ("+1e3ms", 0, Some(("13.000 ms", "0.013000", DelayMode::PrependSilenceDuration))),
        ("+12abcms", 256, Some(("12.000 ms", "0.006667", DelayMode::PrependSilenceDuration))),
        ("+12abcms", 0, Some(("12.000 ms", "0.012000", DelayMode::PrependSilenceDuration))),
        ("-1,5ms", 256, Some(("-1.500 ms", "0:00:00.006833", DelayMode::Start))),
        ("-1,5ms", 0, Some(("-1.500 ms", "0:00:00.001500", DelayMode::Start))),
        ("+9999999999999ms", 256, Some(("9999999999999.000 ms", "9999999999.993666", DelayMode::PrependSilenceDuration))),
        ("+9999999999999ms", 0, Some(("9999999999999.000 ms", "9999999999.999001", DelayMode::PrependSilenceDuration))),
        ("+5@inf", 256, Some(("0.000 ms", "0:00:00.005333", DelayMode::Start))),
        ("+5@inf", 0, Some(("0.000 ms", "0.000000", DelayMode::PrependSilenceDuration))),
        ("+5@nan", 256, Some(("nan ms", "nan", DelayMode::PrependSilenceDuration))),
        ("+5@nan", 0, Some(("nan ms", "nan", DelayMode::PrependSilenceDuration))),
        ("-5@inf", 256, Some(("-0.000 ms", "0:00:00.005333", DelayMode::Start))),
        ("-5@inf", 0, Some(("-0.000 ms", "-0.000000", DelayMode::PrependSilenceDuration))),
        ("5ms", 256, None),
        ("5ms", 0, None),
        ("+0@pal", 256, None),
        ("+0@pal", 0, None),
        ("+1.2.3s", 256, None),
        ("+1.2.3s", 0, None),
        ("+5", 256, None),
        ("+5", 0, None),
        ("+5@abc", 256, None),
        ("+5@abc", 0, None),
        ("+5@1/0", 256, None),
        ("+5@1/0", 0, None),
        ("+@pal", 256, None),
        ("+@pal", 0, None),
        ("", 256, None),
        ("", 0, None),
        ("-", 256, None),
        ("-", 0, None),
        ("+ms", 256, None),
        ("+ms", 0, None),
        ("+.ms", 256, None),
        ("+.ms", 0, None),
        ("+5.ms", 256, Some(("5.000 ms", "0:00:00.000333", DelayMode::Start))),
        ("+5.ms", 0, Some(("5.000 ms", "0.005000", DelayMode::PrependSilenceDuration))),
        ("+5@-25", 256, None),
        ("+5@-25", 0, None),
        ("+5@0", 256, None),
        ("+5@0", 0, None),
        ("+5@/25", 256, None),
        ("+5@/25", 0, None),
        ("+5@25/", 256, None),
        ("+5@25/", 0, None),
        ("+5@1.2.3/4", 256, None),
        ("+5@1.2.3/4", 0, None),
        ("+1.2.3@25", 256, None),
        ("+1.2.3@25", 0, None),
        ("+5@25/0.0", 256, None),
        ("+5@25/0.0", 0, None),
        ("-1@0.5", 256, Some(("-2000.000 ms", "0:00:02.005333", DelayMode::Start))),
        ("-1@0.5", 0, Some(("-2000.000 ms", "0:00:02.0", DelayMode::Start))),
        ("+5@1/a", 256, None),
        ("+5@1/a", 0, None),
        ("+1e999s", 256, Some(("1999000.000 ms", "1998.994667", DelayMode::PrependSilenceDuration))),
        ("+1e999s", 0, Some(("1999000.000 ms", "1999.000000", DelayMode::PrependSilenceDuration))),
        ("-1e-9ms", 256, Some(("-19.000 ms", "0:00:00.024333", DelayMode::Start))),
        ("-1e-9ms", 0, Some(("-19.000 ms", "0:00:00.019000", DelayMode::Start))),
        ("-0.5ms", 256, Some(("-0.500 ms", "0:00:00.005833", DelayMode::Start))),
        ("-0.5ms", 0, Some(("-0.500 ms", "0:00:00.000500", DelayMode::Start))),
        ("+0.5ms", 256, Some(("0.500 ms", "0:00:00.004833", DelayMode::Start))),
        ("+0.5ms", 0, Some(("0.500 ms", "0.000500", DelayMode::PrependSilenceDuration))),
        ("+0.0000001ms", 256, Some(("0.000 ms", "0:00:00.005333", DelayMode::Start))),
        ("+0.0000001ms", 0, Some(("0.000 ms", "0.000000", DelayMode::PrependSilenceDuration))),
    ];

    #[rustfmt::skip]
    const CLOSEST_CASES: &[(i64, &[u32], u32)] = &[
        (0, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 96),
        (96, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 96),
        (100, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 96),
        (104, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 96),
        (105, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 112),
        (136, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 128),
        (144, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 128),
        (145, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 160),
        (300, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 320),
        (352, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 320),
        (1000, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 640),
        (-50, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 96),
        (640, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 640),
        (641, &[96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640], 640),
        (10, &[5, 15], 5),
        (10, &[15, 5], 15),
        (7, &[3, 11, 9], 9),
    ];

    #[test]
    fn delay_matches_python() {
        for &(inp, comp, ref expected) in DELAY_CASES {
            let got = convert_delay_to_ms(inp, comp);
            match expected {
                Some((p, x, m)) => {
                    assert_eq!(
                        got,
                        Ok((p.to_string(), x.to_string(), *m)),
                        "{inp:?} {comp}"
                    )
                }
                None => assert_eq!(got, Err(()), "{inp:?} {comp}"),
            }
        }
        // Python: OverflowError (timedelta) / float inf formatting.
        let huge = format!("-{}s", "9".repeat(400));
        assert_eq!(convert_delay_to_ms(&huge, 256), Err(()));
        assert_eq!(convert_delay_to_ms(&huge, 0), Err(()));
    }

    #[test]
    fn delay_seconds_for_dee() {
        let secs = |inp, comp| delay_seconds(inp, comp).map(|(m, s)| (m, format!("{s:.6}")));
        // trimmed: DDP minus 16/3 ms
        assert_eq!(
            secs("+0ms", 256),
            Ok((DelayMode::Start, "0.005333".to_string()))
        );
        assert_eq!(
            secs("+100ms", 256),
            Ok((DelayMode::PrependSilenceDuration, "0.094667".to_string()))
        );
        assert_eq!(
            secs("-24ms", 0),
            Ok((DelayMode::Start, "0.024000".to_string()))
        );
        assert_eq!(
            secs("-3700s", 0),
            Ok((DelayMode::Start, "3700.000000".to_string()))
        );
        assert_eq!(
            secs("-100000s", 256),
            Ok((DelayMode::Start, "100000.005333".to_string()))
        );
        assert_eq!(
            secs("-0ms", 0),
            Ok((DelayMode::PrependSilenceDuration, "-0.000000".to_string()))
        );
        assert_eq!(secs("100ms", 256), Err(()));
        assert_eq!(secs("+5@nan", 256), Err(()));
    }

    #[test]
    fn dee_delay_options() {
        let opt = |inp, comp| delay_options(inp, comp).unwrap();
        assert_eq!(opt("+0ms", 256), ["--start", "0.005333"]);
        assert_eq!(opt("+100ms", 256), ["--add-silence", "0.094667:0"]);
        assert_eq!(opt("-24ms", 0), ["--start", "0.024"]);
        assert_eq!(opt("+1s", 0), ["--add-silence", "1:0"]);
        // nothing to do
        assert!(opt("+0ms", 0).is_empty());
        assert!(opt("-0ms", 0).is_empty());
        assert!(opt("+5.3333ms", 256).is_empty());
        assert_eq!(delay_options("x", 256), Err(()));
    }

    #[test]
    fn closest_allowed_matches_python() {
        for &(v, allowed, expected) in CLOSEST_CASES {
            assert_eq!(find_closest_allowed(v, allowed), expected, "{v}");
        }
    }
}

#[cfg(test)]
mod level_tests {}
