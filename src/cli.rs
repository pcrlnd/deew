//! Hand-written emulation of the `argparse` setup used by the Python version.
//!
//! argparse uses multi-letter single-dash flags (`-ti`, `-dm`, ...), which
//! the usual Rust parsers cannot express, so the (small) subset of argparse
//! behaviour that deew relies on is reimplemented here.

use crate::help::{help, wrap_help};
use crate::probe::{TrackIndex, TrackParseError};
use crate::rprintln;
use crate::term::console_width;

#[derive(Debug, Clone)]
pub struct Args {
    pub input: Option<Vec<String>>, // None if -i/--input never given
    pub track_index: TrackIndex,    // default 0
    pub output: Option<String>,
    /// `-on NAME`: the name of the single output file (raw)
    pub output_name: Option<String>,
    /// `-ot TEMPLATE`: the name template of the outputs (raw)
    pub output_template: Option<String>,
    pub ddp_mode: Option<String>,
    pub ddp_atmos_mode: Option<String>,
    pub ac4_ims_mode: Option<String>,
    pub format: String, // default "ddp" (raw, not lowercased)
    pub bitrate: Option<i64>,
    pub downmix: Option<i64>,
    pub delay: Option<String>,
    pub drc: Option<String>, // None: the default of the format
    pub dialnorm: i64,       // default 0
    pub instances: Option<String>,
    /// `-p MODE` (raw)
    pub pipe: Option<String>,
    pub keeptemp: bool,
    pub keep_log: bool,
    pub output_to_input: bool,
    pub disable_lfe: bool,
    /// `-sps on|off` (raw)
    pub surround_phase_shift: Option<String>,
    /// `-lpf on|off` (raw)
    pub low_pass_filter: Option<String>,
    /// `-s3a on|off` (raw)
    pub surround_3db_attenuation: Option<String>,
    /// `-wm MODE` (raw)
    pub warp_mode: Option<String>,
    /// `-bc on|off` (raw)
    pub bed_conform: Option<String>,
    /// `-fg on|off` (raw)
    pub fill_gaps: Option<String>,
    pub measure_only: bool,
    pub list_bitrates: bool,
    pub long_argument: bool,
    pub no_prompt: bool,
    /// Hidden `--probe-json`: print the probe of the inputs as JSON (for the GUI).
    pub probe_json: bool,
    pub print_logos: bool,
    pub changelog: bool,
    pub get_tools: bool,
    /// `-u [all]`: update deew and the programs next to it
    pub update: bool,
    /// `-u all`: also install the missing ones
    pub update_all: bool,
    pub config: bool,
    pub generate_config: bool,
    /// `--migrate-config`: bring an old config.toml to the current layout
    pub migrate_config: bool,
    /// `-tp DIR` (raw): overrides the config's `temp_path` for one run
    pub temp_path: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            input: None,
            track_index: TrackIndex::audio(0),
            output: None,
            output_name: None,
            output_template: None,
            ddp_mode: None,
            ddp_atmos_mode: None,
            ac4_ims_mode: None,
            format: "ddp".to_string(),
            bitrate: None,
            downmix: None,
            delay: None,
            drc: None,
            dialnorm: 0,
            instances: None,
            pipe: None,
            keeptemp: false,
            keep_log: false,
            output_to_input: false,
            disable_lfe: false,
            surround_phase_shift: None,
            low_pass_filter: None,
            surround_3db_attenuation: None,
            warp_mode: None,
            bed_conform: None,
            fill_gaps: None,
            measure_only: false,
            list_bitrates: false,
            long_argument: false,
            no_prompt: false,
            probe_json: false,
            print_logos: false,
            changelog: false,
            get_tools: false,
            update: false,
            update_all: false,
            config: false,
            generate_config: false,
            migrate_config: false,
            temp_path: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Help,
    FullHelp,
    Version,
    /// `nargs='*'`
    Many,
    Str,
    Int,
    /// `-ti`: `N`, `a:N` or `s:N`
    Track,
    Flag,
    /// `nargs='?'`, `choices=['all']`
    OptionalAll,
}

/// (short, long, kind)
const OPTIONS: &[(&str, &str, Kind)] = &[
    ("-h", "--help", Kind::Help),
    ("-fh", "--full-help", Kind::FullHelp),
    ("-v", "--version", Kind::Version),
    ("-u", "--update", Kind::OptionalAll),
    ("-i", "--input", Kind::Many),
    ("-ti", "--track-index", Kind::Track),
    ("-o", "--output", Kind::Str),
    ("-oi", "--output-to-input", Kind::Flag),
    ("-on", "--output-name", Kind::Str),
    ("-ot", "--output-template", Kind::Str),
    ("-f", "--format", Kind::Str),
    ("", "--ddp-mode", Kind::Str),
    ("", "--ddp-atmos-mode", Kind::Str),
    ("", "--ac4-ims-mode", Kind::Str),
    ("-b", "--bitrate", Kind::Int),
    ("-dm", "--downmix", Kind::Int),
    ("-dl", "--disable-lfe", Kind::Flag),
    ("-sps", "--surround-phase-shift", Kind::Str),
    ("-lpf", "--low-pass-filter", Kind::Str),
    ("-s3a", "--surround-3db-attenuation", Kind::Str),
    ("-wm", "--warp-mode", Kind::Str),
    ("-bc", "--bed-conform", Kind::Str),
    ("-fg", "--fill-gaps", Kind::Str),
    // hidden alias of `-sps off`
    ("-d", "--delay", Kind::Str),
    ("-r", "--drc", Kind::Str),
    ("-dn", "--dialnorm", Kind::Int),
    ("-in", "--instances", Kind::Str),
    ("-p", "--pipe", Kind::Str),
    ("-tp", "--temp-path", Kind::Str),
    ("-k", "--keeptemp", Kind::Flag),
    ("-kl", "--keep-log", Kind::Flag),
    ("-mo", "--measure-only", Kind::Flag),
    ("-lb", "--list-bitrates", Kind::Flag),
    ("-la", "--long-argument", Kind::Flag),
    ("-np", "--no-prompt", Kind::Flag),
    ("-pl", "--print-logos", Kind::Flag),
    ("-cl", "--changelog", Kind::Flag),
    ("-gt", "--get-tools", Kind::Flag),
    ("-c", "--config", Kind::Flag),
    ("-gc", "--generate-config", Kind::Flag),
    ("", "--migrate-config", Kind::Flag),
    // hidden: the probe of the inputs as JSON, for the GUI
    ("", "--probe-json", Kind::Flag),
];

type Opt = (&'static str, &'static str, Kind);

/// Why parsing stopped early.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Help,
    FullHelp,
    Version,
    Error(String),
}

/// Classification of a command line token, like argparse's pattern string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tok {
    /// Looks like an option (`O`).
    Option,
    /// A value / positional (`A`).
    Arg,
    /// The first `--`; it and everything after it is never an option.
    Dashes,
}

fn lookup(token: &str) -> Option<&'static Opt> {
    OPTIONS
        .iter()
        .find(|(s, l, _)| (!s.is_empty() && *s == token) || *l == token)
}

/// Split `--long=value` / `-x=value` into the option and its explicit value.
fn lookup_with_explicit(token: &str) -> Option<(&'static Opt, Option<&str>)> {
    if let Some(opt) = lookup(token) {
        return Some((opt, None));
    }
    let (name, value) = token.split_once('=')?;
    lookup(name).map(|opt| (opt, Some(value)))
}

/// `^-\d+$|^-\d*\.\d+$`
fn negative_number_like(token: &str) -> bool {
    let Some(rest) = token.strip_prefix('-') else {
        return false;
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    match rest.split_once('.') {
        None => !rest.is_empty() && digits(rest),
        Some((int, frac)) => digits(int) && !frac.is_empty() && digits(frac),
    }
}

fn looks_like_option(token: &str) -> bool {
    if !token.starts_with('-') {
        return false;
    }
    if lookup_with_explicit(token).is_some() {
        return true;
    }
    if token.len() == 1 || negative_number_like(token) || token.contains(' ') {
        return false;
    }
    true
}

fn classify(argv: &[String]) -> Vec<Tok> {
    let mut seen_dashes = false;
    argv.iter()
        .map(|t| {
            if seen_dashes {
                Tok::Arg
            } else if t == "--" {
                seen_dashes = true;
                Tok::Dashes
            } else if looks_like_option(t) {
                Tok::Option
            } else {
                Tok::Arg
            }
        })
        .collect()
}

/// Python `int()` semantics for base 10 (ASCII digits only), saturating on
/// overflow instead of growing without bound.
fn py_int(s: &str) -> Option<i64> {
    let t = s.trim();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
        || !digits.bytes().all(|b| b.is_ascii_digit() || b == b'_')
    {
        return None;
    }
    let mut value: i64 = 0;
    let mut overflow = false;
    for b in digits.bytes().filter(|b| *b != b'_') {
        match value
            .checked_mul(10)
            .and_then(|v| v.checked_add(i64::from(b - b'0')))
        {
            Some(v) => value = v,
            None => {
                overflow = true;
                break;
            }
        }
    }
    Some(match (overflow, neg) {
        (true, true) => i64::MIN,
        (true, false) => i64::MAX,
        (false, true) => -value,
        (false, false) => value,
    })
}

fn display_name(opt: &Opt) -> String {
    if opt.0.is_empty() {
        return opt.1.to_string();
    }
    format!("{}/{}", opt.0, opt.1)
}

fn set_flag(args: &mut Args, long: &str) {
    match long {
        "--keeptemp" => args.keeptemp = true,
        "--keep-log" => args.keep_log = true,
        "--output-to-input" => args.output_to_input = true,
        "--disable-lfe" => args.disable_lfe = true,
        "--measure-only" => args.measure_only = true,
        "--list-bitrates" => args.list_bitrates = true,
        "--long-argument" => args.long_argument = true,
        "--no-prompt" => args.no_prompt = true,
        "--print-logos" => args.print_logos = true,
        "--changelog" => args.changelog = true,
        "--get-tools" => args.get_tools = true,
        "--config" => args.config = true,
        "--generate-config" => args.generate_config = true,
        "--migrate-config" => args.migrate_config = true,
        "--probe-json" => args.probe_json = true,
        _ => unreachable!("not a flag: {long}"),
    }
}

fn set_int(args: &mut Args, long: &str, v: i64) {
    match long {
        "--bitrate" => args.bitrate = Some(v),
        "--downmix" => args.downmix = Some(v),
        "--dialnorm" => args.dialnorm = v,
        _ => unreachable!("not an int option: {long}"),
    }
}

fn set_str(args: &mut Args, long: &str, v: String) {
    match long {
        "--output" => args.output = Some(v),
        "--output-name" => args.output_name = Some(v),
        "--output-template" => args.output_template = Some(v),
        "--format" => args.format = v,
        "--ddp-mode" => args.ddp_mode = Some(v),
        "--ddp-atmos-mode" => args.ddp_atmos_mode = Some(v),
        "--ac4-ims-mode" => args.ac4_ims_mode = Some(v),
        "--delay" => args.delay = Some(v),
        "--drc" => args.drc = Some(v),
        "--instances" => args.instances = Some(v),
        "--pipe" => args.pipe = Some(v),
        "--temp-path" => args.temp_path = Some(v),
        "--surround-phase-shift" => args.surround_phase_shift = Some(v),
        "--low-pass-filter" => args.low_pass_filter = Some(v),
        "--surround-3db-attenuation" => args.surround_3db_attenuation = Some(v),
        "--warp-mode" => args.warp_mode = Some(v),
        "--bed-conform" => args.bed_conform = Some(v),
        "--fill-gaps" => args.fill_gaps = Some(v),
        _ => unreachable!("not a string option: {long}"),
    }
}

fn try_parse(argv: &[String]) -> Result<Args, Outcome> {
    let toks = classify(argv);
    let mut args = Args::default();
    let mut extras: Vec<&str> = Vec::new();
    let mut i = 0;

    while i < argv.len() {
        let token = argv[i].as_str();
        i += 1;
        if toks[i - 1] == Tok::Dashes {
            // `--` and everything after it is left over.
            extras.extend(argv[i - 1..].iter().map(String::as_str));
            break;
        }
        let found = if toks[i - 1] == Tok::Option {
            lookup_with_explicit(token)
        } else {
            None
        };
        let Some((opt, explicit)) = found else {
            extras.push(token);
            continue;
        };
        let name = display_name(opt);

        match opt.2 {
            Kind::Help | Kind::FullHelp | Kind::Version | Kind::Flag => {
                if let Some(value) = explicit {
                    return Err(Outcome::Error(format!(
                        "argument {name}: ignored explicit argument '{value}'"
                    )));
                }
                match opt.2 {
                    Kind::Help => return Err(Outcome::Help),
                    Kind::FullHelp => return Err(Outcome::FullHelp),
                    Kind::Version => return Err(Outcome::Version),
                    _ => set_flag(&mut args, opt.1),
                }
            }
            Kind::OptionalAll => {
                let value = match explicit {
                    Some(value) => Some(value),
                    None if i < argv.len() && toks[i] == Tok::Arg => {
                        i += 1;
                        Some(argv[i - 1].as_str())
                    }
                    None => None,
                };
                if let Some(value) = value
                    && value != "all"
                {
                    return Err(Outcome::Error(format!(
                        "argument {name}: invalid choice: '{value}' (choose from 'all')"
                    )));
                }
                args.update = true;
                args.update_all = value.is_some();
            }
            Kind::Many => {
                if let Some(value) = explicit {
                    args.input = Some(vec![value.to_string()]);
                    continue;
                }
                let start = i;
                while i < argv.len() && toks[i] == Tok::Arg {
                    i += 1;
                }
                args.input = Some(argv[start..i].to_vec());
            }
            Kind::Str | Kind::Int | Kind::Track => {
                let value = match explicit {
                    Some(value) => value,
                    None => {
                        if i >= argv.len() || toks[i] != Tok::Arg {
                            return Err(Outcome::Error(format!(
                                "argument {name}: expected one argument"
                            )));
                        }
                        i += 1;
                        argv[i - 1].as_str()
                    }
                };
                if opt.2 == Kind::Track {
                    args.track_index = TrackIndex::parse(value).map_err(|why| {
                        Outcome::Error(format!(
                            "argument {name}: {}",
                            match why {
                                TrackParseError::NotAnInt =>
                                    format!("invalid int value: '{value}'"),
                                TrackParseError::Negative =>
                                    format!("invalid track index: '{value}', it can't be negative"),
                                TrackParseError::Malformed =>
                                    format!("invalid track index: '{value}', use N, a:N or s:N"),
                            }
                        ))
                    })?;
                } else if opt.2 == Kind::Int {
                    let Some(n) = py_int(value) else {
                        return Err(Outcome::Error(format!(
                            "argument {name}: invalid int value: '{value}'"
                        )));
                    };
                    set_int(&mut args, opt.1, n);
                } else {
                    set_str(&mut args, opt.1, value.to_string());
                }
            }
        }
    }

    if !extras.is_empty() {
        return Err(Outcome::Error(format!(
            "unrecognized arguments: {}",
            extras.join(" ")
        )));
    }
    Ok(args)
}

/// The usage block (header, version and the usage lines).
fn usage_markup() -> String {
    let text = help(false);
    let usage = text
        .split_once("\n\n[yellow]FLAGS")
        .map_or(text.as_str(), |(usage, _)| usage);
    wrap_help(usage, console_width())
}

/// Print the help to stdout (the Python version prints it through rich):
/// `full` includes the advanced options.
pub fn print_help(full: bool) {
    rprintln!(
        "[not bold white]{}[/not bold white]",
        wrap_help(&help(full), console_width())
    );
}

/// Print the usage block followed by `deew: error: <message>` and exit with 2.
pub fn usage_error(message: &str) -> ! {
    rprintln!("[not bold white]{}[/not bold white]", usage_markup());
    rprintln!(
        "[not bold white]deew: error: {}[/not bold white]",
        message.trim()
    );
    std::process::exit(2);
}

/// Parse the command line for `--probe-json`: nothing is printed, the
/// problem (also help and version, which make no sense there) is the message.
pub fn parse_quiet(argv: &[String]) -> Result<Args, String> {
    try_parse(argv).map_err(|outcome| match outcome {
        Outcome::Error(message) => message,
        _ => "-h, -fh and -v can't be used with --probe-json".to_string(),
    })
}

/// Parse the command line (without the program name). Prints and exits on
/// help, version and errors.
pub fn parse(argv: &[String]) -> Args {
    match try_parse(argv) {
        Ok(args) => args,
        Err(Outcome::Help) => {
            print_help(false);
            std::process::exit(0);
        }
        Err(Outcome::FullHelp) => {
            print_help(true);
            std::process::exit(0);
        }
        Err(Outcome::Version) => {
            crate::info::print_version();
        }
        Err(Outcome::Error(message)) => usage_error(&message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(argv: &[&str]) -> Result<Args, Outcome> {
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        try_parse(&argv)
    }

    fn ok(argv: &[&str]) -> Args {
        p(argv).unwrap_or_else(|e| panic!("{argv:?}: {e:?}"))
    }

    #[test]
    fn every_option() {
        let a = ok(&[
            "-i", "a.mkv", "b.mkv", "-ti", "2", "-o", "out", "-f", "DD", "-b", "640", "-dm", "2",
            "-d", "+5ms", "-r", "speech", "-dn", "-27", "-in", "50%", "-k", "-kl", "-mo", "-oi",
            "-dl", "-lb", "-la", "-np", "-pl", "-cl", "-gt", "-c", "-gc",
        ]);
        assert_eq!(
            a.input,
            Some(vec!["a.mkv".to_string(), "b.mkv".to_string()])
        );
        assert_eq!(a.track_index, TrackIndex::audio(2));
        assert_eq!(a.output.as_deref(), Some("out"));
        assert_eq!(a.format, "DD");
        assert_eq!(a.bitrate, Some(640));
        assert_eq!(a.downmix, Some(2));
        assert_eq!(a.delay.as_deref(), Some("+5ms"));
        assert_eq!(a.drc.as_deref(), Some("speech"));
        assert_eq!(a.dialnorm, -27);
        assert_eq!(a.instances.as_deref(), Some("50%"));
        assert!(a.keeptemp && a.keep_log && a.measure_only && a.output_to_input && a.disable_lfe);
        assert!(a.list_bitrates && a.long_argument && a.no_prompt && a.print_logos);
        assert!(a.changelog && a.get_tools && a.config && a.generate_config);
    }

    #[test]
    fn negative_numbers() {
        assert_eq!(ok(&["-dn", "-5"]).dialnorm, -5);
        assert_eq!(ok(&["-dn", "-31"]).dialnorm, -31);
        assert_eq!(ok(&["-d", "-5"]).delay.as_deref(), Some("-5"));
        assert_eq!(ok(&["-d", "-.5"]).delay.as_deref(), Some("-.5"));
        assert_eq!(ok(&["-d", "-1.5"]).delay.as_deref(), Some("-1.5"));
    }
}
