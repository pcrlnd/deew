//! Running one input through ffmpeg / truehdd / harletty and the DEE tools, with
//! progress reporting.

use crate::deewlog::{self, LogData, LogSpec, StageLog, Stream};
use crate::error::escape;
use crate::events;
use crate::harletty;
use crate::interrupt;
use crate::pipe;
use crate::plan::Format;
use crate::ui::{Bar, Stage, Ui, clock};
use crate::util::{Gating, Level, basename, clamp_i, file_name};
use regex::Regex;
use serde_json::{Value, json};
use std::io::Read;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

/// Everything needed to encode one input. The command lines are empty for
/// the stages a job does not have.
#[derive(Debug, Clone)]
pub struct Job {
    pub input: String,
    /// Duration in seconds, -1 if unknown.
    pub length: f64,
    pub format: Format,
    /// ffmpeg: converts the input to the wav, or for the Atmos formats copies
    /// the TrueHD track to stdout, which is piped into truehdd. With `pipe`
    /// the output is raw PCM on stdout.
    pub ffmpeg_args: Vec<String>,
    /// The audio goes from ffmpeg straight into DEE (the first DEE command of
    /// the job): this is the DEE input path, see `pipe`. There is no wav.
    pub pipe: Option<String>,
    /// truehdd (or harletty, see `decoder`): decodes the Atmos formats' input.
    pub decode_args: Vec<String>,
    /// Which program `decode_args` is.
    pub decoder: Decoder,
    /// `dee_measure_loudness`, for `-mo` and a custom dialnorm.
    pub measure_args: Vec<String>,
    /// The encoder (empty for `-mo`).
    pub encode_args: Vec<String>,
    /// `-mo`: the result shows the gating and the speech share too.
    pub measure_only: bool,
    /// The wav, or the `.atmos` file, already exists.
    pub intermediate_exists: bool,
    /// The wav, or the `.atmos` file.
    pub intermediate: String,
    /// Loudness manifest written by the measurement.
    pub loudness_path: String,
    /// Custom dialnorm that goes into the manifest, 0 for none.
    pub dialnorm: i64,
    /// Custom dialnorm given to DEE with `skip:dialnorm=N` (not for AC4).
    pub skip_dialnorm: Option<i64>,
    /// Bitrate in kbit/s of the encode, when known (sizes the progress of a
    /// piped encode that follows a measurement).
    pub bitrate: Option<u32>,
    pub output_path: String,
    /// Files in the temp directory that are removed afterwards (not with `-k`).
    pub temp_files: Vec<String>,
    /// Files truehdd listed in its result (also the extra parts of a split
    /// output), filled by the decode and removed with the temp files.
    pub decoded_files: Arc<Mutex<Vec<String>>>,
    /// DEE's `--temp-dir` for this job, removed with everything in it when the job ends.
    pub dee_temp: String,
    /// The report of `-kl`.
    pub log: Option<LogSpec>,
}

/// The program that decodes the input of an Atmos format into a `.atmos`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Decoder {
    /// TrueHD Atmos.
    #[default]
    Truehdd,
    /// DTS:X and Auro-3D.
    Harletty {
        /// The warning shown before the decode for a presentation harletty
        /// decodes experimentally.
        experimental: Option<String>,
        /// The duration of the input is exact enough to compare the decoded
        /// length with (not for the estimate of a raw stream).
        check_length: bool,
    },
}

/// Settings shared by all jobs.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub keep_temp: bool,
    /// `-kl`: keep TrueHD's log and write the report of the job.
    pub keep_log: bool,
}

// ---------------------------------------------------------------------------
// Progress of one step

/// Where DEE's overall percentage leaves the first of its two steps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FirstStep {
    /// The first step ends at this percentage (50 for most formats).
    EndsAt(f64),
    /// The first step does not report a usable percentage (a pulsing bar).
    Pulsing,
}

impl FirstStep {
    /// The first step of a DEE run that measures and encodes in one process
    /// (`Step 1/2`). DEE 6.7 switches DD, DDP, AC4 and DDP Atmos at 50 %,
    /// TrueHD Atmos at 42 %; non-Atmos TrueHD preprocesses for about 2 %.
    pub fn of_format(format: Format) -> FirstStep {
        match format {
            Format::ThdAtmos => FirstStep::EndsAt(42.0),
            Format::Thd => FirstStep::Pulsing,
            _ => FirstStep::EndsAt(50.0),
        }
    }
}

/// What the bar shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shown {
    /// 0 to 100 within the current step.
    Percent(f64),
    Pulse,
}

/// Maps the overall percentage of a DEE run to 0 to 100 % per step.
#[derive(Debug, Clone)]
pub struct StepMap {
    first: FirstStep,
    /// The measurement (first step) is running.
    measuring: bool,
    /// Overall percentage where the second step began.
    start: f64,
    /// The last overall percentage.
    raw: f64,
    shown: f64,
}

impl StepMap {
    pub fn new(stage: Stage, first: FirstStep) -> StepMap {
        StepMap {
            first,
            measuring: stage == Stage::Measure,
            start: 0.0,
            raw: 0.0,
            shown: 0.0,
        }
    }

    /// What the bar shows at the beginning of the current step.
    pub fn initial(&self) -> Shown {
        if self.measuring && self.first == FirstStep::Pulsing {
            Shown::Pulse
        } else {
            Shown::Percent(0.0)
        }
    }

    /// DEE began a step; the bar starts again at 0.
    pub fn step(&mut self, stage: Stage) -> Shown {
        self.measuring = stage == Stage::Measure;
        if !self.measuring {
            self.start = self.raw;
        }
        self.shown = 0.0;
        self.initial()
    }

    /// DEE reported `percent` (0 to 100) overall.
    pub fn progress(&mut self, percent: f64) -> Shown {
        self.raw = percent.clamp(0.0, 100.0);
        let value = if self.measuring {
            match self.first {
                FirstStep::Pulsing => return Shown::Pulse,
                FirstStep::EndsAt(end) => self.raw / end * 100.0,
            }
        } else if self.start >= 100.0 {
            100.0
        } else {
            (self.raw - self.start) / (100.0 - self.start) * 100.0
        };
        let value = if value.is_nan() { 0.0 } else { value };
        self.shown = self.shown.max(value.clamp(0.0, 100.0));
        Shown::Percent(self.shown)
    }
}

/// Which part of a piped DEE process is running.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PipeStep {
    /// DEE reads the stream from ffmpeg (a measurement, or a single encode step).
    Reading,
    /// DEE encodes what it kept after a measurement; ffmpeg is done.
    Writing,
}

/// The length to size a piped step with: the probed one, else the one a
/// finished ffmpeg of an earlier phase taught (`carried`) or of this phase
/// (`own`, only once it ended successfully). -1 if unknown.
pub fn effective_length(known: f64, carried: Option<f64>, own: Option<f64>) -> f64 {
    [Some(known), carried, own]
        .into_iter()
        .flatten()
        .find(|l| l.is_finite() && *l > 0.0)
        .unwrap_or(-1.0)
}

/// What the bar shows during a piped DEE step, which prints no usable
/// progress of its own. `seconds` is how far ffmpeg got while DEE reads; `size`
/// is the output size so far while DEE encodes its kept copy (the output grows
/// to `bitrate * length`, CBR). `length` in seconds, <= 0 if unknown.
pub fn piped_shown(
    step: PipeStep,
    seconds: f64,
    size: Option<u64>,
    bitrate: Option<u32>,
    length: f64,
) -> Shown {
    if length.is_nan() || length <= 0.0 || length.is_infinite() {
        return Shown::Pulse;
    }
    match step {
        PipeStep::Reading => {
            let percent = seconds / length * 100.0;
            Shown::Percent(if percent.is_nan() {
                0.0
            } else {
                percent.clamp(0.0, 100.0)
            })
        }
        PipeStep::Writing => match bitrate.filter(|&b| b > 0) {
            None => Shown::Pulse,
            Some(kbps) => {
                let expected = f64::from(kbps) * 125.0 * length;
                let percent = size.unwrap_or(0) as f64 / expected * 100.0;
                Shown::Percent(percent.clamp(0.0, 99.0))
            }
        },
    }
}

fn show(bar: &Bar, shown: Shown) {
    match shown {
        Shown::Percent(percent) => bar.percent(percent),
        Shown::Pulse => bar.indeterminate(),
    }
}

// ---------------------------------------------------------------------------
// Output parsing

static FFMPEG_TIME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"time=([^ \t\r\n]+)").expect("valid regex"));
static FFMPEG_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\[[^\]]*@ 0x[0-9a-fA-F]+\][ \t\r\n]*").expect("valid regex"));
static DEE_PROGRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[[=> ]*\][ \t\r\n]*([0-9]+) %").expect("valid regex"));
static DEE_STEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Step ([0-9]+)/([0-9]+) : (.+)").expect("valid regex"));
static DEE_LOUDNESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"measured_loudness=(-?[0-9]+(?:\.[0-9]+)?)").expect("valid regex")
});
static DEE_GATING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[^A-Za-z0-9_])gating=([A-Za-z_]+)").expect("valid regex"));
static DEE_SPEECH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^A-Za-z0-9_])speech_percentage=(-?[0-9]+(?:\.[0-9]+)?)")
        .expect("valid regex")
});
static DEE_ITU: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^A-Za-z0-9_])itu_loudness=(-?[0-9]+(?:\.[0-9]+)?)").expect("valid regex")
});
static DEE_RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^A-Za-z0-9_])loudness_range=(-?[0-9]+(?:\.[0-9]+)?)").expect("valid regex")
});
static DEE_TRUE_PEAK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^A-Za-z0-9_])true_peak=(-?[0-9]+(?:\.[0-9]+)?)").expect("valid regex")
});
static DEE_ATMOS_TYPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Atmos loudness type: ([A-Za-z_]+)").expect("valid regex"));
static DEE_ERROR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"ERROR: (.*)").expect("valid regex"));
static DEE_WARNING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"WARNING: (.*)").expect("valid regex"));

/// `HH:MM:SS.xx` to seconds.
pub fn stamp_to_sec(stamp: &str) -> Option<f64> {
    let mut parts = stamp.split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    if !seconds.is_finite() {
        return None;
    }
    Some((hours * 3600 + minutes * 60) as f64 + seconds)
}

/// Progress (0 to 100) reported by a line of the ffmpeg statistics.
pub fn ffmpeg_percent(line: &str, length: f64) -> Option<f64> {
    if !line.contains('=') {
        return None;
    }
    let stamp = FFMPEG_TIME.captures(line)?;
    let seconds = stamp_to_sec(&stamp[1])?;
    let percent = seconds / (length / 100.0);
    percent.is_finite().then(|| percent.clamp(0.0, 100.0))
}

/// Seconds of media reported by a line of the ffmpeg statistics.
pub fn ffmpeg_seconds(line: &str) -> Option<f64> {
    if !line.contains('=') {
        return None;
    }
    let seconds = stamp_to_sec(&FFMPEG_TIME.captures(line)?[1])?;
    (seconds.is_finite() && seconds >= 0.0).then_some(seconds)
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeeEvent {
    /// Measured loudness, rounded and clamped to -31..0.
    Measured(i64),
    /// How the measurement was gated.
    Gating(Gating),
    /// Share of speech in percent, rounded.
    Speech(i64),
    /// Program loudness (ITU-R BS.1770) in tenths of LKFS.
    Program(i64),
    /// Loudness range in tenths of LU.
    Range(i64),
    /// True peak in tenths of dBTP.
    TruePeak(i64),
    /// Overall progress of the tool, 0 to 100.
    Progress(f64),
    /// A new step began (`Step 2/2 : Encoding`).
    Step(Stage),
    /// The message of an error line.
    Error(String),
    /// The message of a warning line.
    Warning(String),
}

/// Interprets the lines printed by the DEE tools (also through dee_shim,
/// which can glue its own lines in front of one of DEE).
#[derive(Debug, Clone, Default)]
pub struct DeeParser {
    /// Report the measured loudness as it is, not clamped to the dialnorm range.
    unclamped: bool,
    /// DEE repeats errors and warnings at the end.
    seen: Vec<String>,
    /// Inside the binaural block of an Atmos measurement: its loudness is not
    /// reported, only the multichannel one is.
    skip_loudness: bool,
}

impl DeeParser {
    pub fn new() -> DeeParser {
        DeeParser::default()
    }

    /// For `-mo`, where the loudness is the result and not a dialnorm.
    pub fn unclamped() -> DeeParser {
        DeeParser {
            unclamped: true,
            ..DeeParser::default()
        }
    }

    fn new_message(&mut self, message: &str) -> bool {
        let message = message.trim().to_string();
        if message.is_empty() || self.seen.contains(&message) {
            return false;
        }
        self.seen.push(message);
        true
    }

    pub fn feed(&mut self, line: &str) -> Vec<DeeEvent> {
        let mut events = Vec::new();
        if let Some(c) = DEE_ATMOS_TYPE.captures(line) {
            self.skip_loudness = c[1].eq_ignore_ascii_case("binaural");
        }
        if let Some(c) = DEE_STEP.captures(line) {
            let name = c[3].to_lowercase();
            if name.contains("measurement") || name.contains("preprocessing") {
                events.push(DeeEvent::Step(Stage::Measure));
            } else if name.contains("encoding") {
                events.push(DeeEvent::Step(Stage::Encode));
            }
        }
        if !self.skip_loudness
            && let Some(value) = DEE_LOUDNESS
                .captures(line)
                .and_then(|c| c[1].parse::<f64>().ok())
                .filter(|v| v.is_finite())
        {
            let rounded = value.round_ties_even() as i64;
            events.push(DeeEvent::Measured(if self.unclamped {
                rounded
            } else {
                clamp_i(rounded, -31, 0)
            }));
        }
        if !self.skip_loudness
            && let Some(gating) = DEE_GATING.captures(line).and_then(|c| Gating::parse(&c[1]))
        {
            events.push(DeeEvent::Gating(gating));
        }
        if !self.skip_loudness
            && let Some(value) = DEE_SPEECH
                .captures(line)
                .and_then(|c| c[1].parse::<f64>().ok())
                .filter(|v| v.is_finite())
        {
            events.push(DeeEvent::Speech(value.round() as i64));
        }
        if !self.skip_loudness
            && let Some(value) = tenths(&DEE_ITU, line)
        {
            events.push(DeeEvent::Program(value));
        }
        if !self.skip_loudness
            && let Some(value) = tenths(&DEE_RANGE, line)
        {
            events.push(DeeEvent::Range(value));
        }
        if !self.skip_loudness
            && let Some(value) = tenths(&DEE_TRUE_PEAK, line)
        {
            events.push(DeeEvent::TruePeak(value));
        }
        if let Some(c) = DEE_PROGRESS.captures(line)
            && let Ok(value) = c[1].parse::<f64>()
        {
            events.push(DeeEvent::Progress(value.min(100.0)));
        }
        if let Some(c) = DEE_ERROR.captures(line)
            && self.new_message(&c[1])
        {
            events.push(DeeEvent::Error(c[1].trim().to_string()));
        }
        if let Some(c) = DEE_WARNING.captures(line)
            && self.new_message(&c[1])
        {
            events.push(DeeEvent::Warning(c[1].trim().to_string()));
        }
        events
    }
}

/// The number of the first capture of `re` in tenths.
fn tenths(re: &Regex, line: &str) -> Option<i64> {
    let value = re.captures(line)?[1].parse::<f64>().ok()?;
    value.is_finite().then(|| (value * 10.0).round() as i64)
}

impl DeeParser {
    /// Whether the parser takes the line as progress, stage, measurement,
    /// error or warning output, whatever it makes of it.
    pub fn recognizes(line: &str) -> bool {
        DEE_STEP.is_match(line)
            || DEE_ATMOS_TYPE.is_match(line)
            || DEE_LOUDNESS.is_match(line)
            || DEE_GATING.is_match(line)
            || DEE_SPEECH.is_match(line)
            || DEE_ITU.is_match(line)
            || DEE_RANGE.is_match(line)
            || DEE_TRUE_PEAK.is_match(line)
            || DEE_PROGRESS.is_match(line)
            || DEE_ERROR.is_match(line)
            || DEE_WARNING.is_match(line)
    }
}

/// An ffmpeg log line without its `[out#0/wav @ 0x5da79dccbe40] ` prefix.
pub fn strip_ffmpeg_prefix(line: &str) -> &str {
    let line = line.trim();
    match FFMPEG_PREFIX.find(line) {
        Some(m) => &line[m.end()..],
        None => line,
    }
}

/// The detail of a failed ffmpeg: the last line that says "error", else the
/// last message (not progress), without ffmpeg's prefix. A full disk names
/// the `temp` path, where ffmpeg writes.
pub fn ffmpeg_detail(last_error: Option<&str>, last_message: Option<&str>, temp: &str) -> String {
    let detail = strip_ffmpeg_prefix(last_error.or(last_message).unwrap_or_default());
    if detail.contains("No space left on device") {
        format!("{detail} (temp path: {temp})")
    } else {
        detail.to_string()
    }
}

/// Whether a line of ffmpeg's log is the last error candidate.
fn is_ffmpeg_error(line: &str) -> bool {
    line.to_lowercase().contains("error")
}

/// The directory of the job's intermediate file, where ffmpeg writes.
fn temp_of(job: &Job) -> String {
    Path::new(&job.intermediate)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Call `f` for every line of `reader`, where both `\r` and `\n` end a line
/// (ffmpeg and DEE end their statistics with `\r`). Invalid UTF-8 is replaced.
pub fn for_each_line<R: Read>(mut reader: R, mut f: impl FnMut(&str)) {
    let mut buf = [0u8; 4096];
    let mut line: Vec<u8> = Vec::new();
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for &byte in &buf[..n] {
            if byte == b'\r' || byte == b'\n' {
                if !line.is_empty() {
                    f(&String::from_utf8_lossy(&line));
                    line.clear();
                }
            } else {
                line.push(byte);
            }
        }
    }
    if !line.is_empty() {
        f(&String::from_utf8_lossy(&line));
    }
}

/// The message of an error in the (JSON) log of truehdd.
fn truehdd_error(line: &str) -> Option<String> {
    let plain = crate::deewlog::strip_ansi(line);
    if let Some(message) = plain.trim().strip_prefix("Error: ") {
        let message = message.trim();
        return (!message.is_empty()).then(|| message.to_string());
    }
    let value: Value = serde_json::from_str(line).ok()?;
    let level = value.get("lvl")?.as_str()?;
    (level.eq_ignore_ascii_case("error")).then(|| value.get("msg")?.as_str().map(str::to_string))?
}

/// Progress (0 to 99) of a `progress` record of the JSON log of truehdd:
/// the decoded `time` of the `length` of the input (seconds, -1 if unknown),
/// else the `frames` of the `totalFrames` (`null` for a piped input). `None`
/// when neither total is known.
fn truehdd_progress(record: &Value, length: f64) -> Option<f64> {
    if record.get("event").and_then(Value::as_str) != Some("progress") {
        return None;
    }
    let fraction = if length > 0.0 {
        record.get("time").and_then(Value::as_f64)? / length
    } else {
        let total = record.get("totalFrames").and_then(Value::as_f64)?;
        if total <= 0.0 {
            return None;
        }
        record.get("frames").and_then(Value::as_f64)? / total
    };
    Some((fraction * 100.0).clamp(0.0, 99.0))
}

/// The `WARN` records of the JSON log of truehdd, per `code`: how many and
/// the first message. truehdd can log hundreds of identical ones.
#[derive(Debug, Default, PartialEq)]
struct TruehddWarnings {
    /// (code, count, first message)
    codes: Vec<(String, u64, String)>,
}

/// The codes of truehdd warnings that matter for the output, with what to
/// tell the user (the damage codes are reported from the `--json` result,
/// the conformance rule ids go to the log only).
const SHOWN_WARNINGS: [(&str, &str); 5] = [
    (
        "bed_conform.metadata_after_probe",
        "Atmos metadata arrived late in a part of the stream, that part keeps its unconformed bed",
    ),
    (
        "bed_conform.bed_exceeds_decoded_channels",
        "the Atmos metadata names a larger bed than was decoded in a part of the stream, that part keeps its decoded channels",
    ),
    (
        "bed_conform.bed_differs_from_major_sync",
        "the Atmos metadata names another bed than the stream header in a part of the stream, the audio follows the header",
    ),
    (
        "bed_conform.declared_objects_without_metadata",
        "the stream declares Atmos objects but no metadata arrived for a part of it",
    ),
    (
        "input.trailing_bytes",
        "the input ends with an incomplete frame, the last bytes were ignored",
    ),
];

impl TruehddWarnings {
    /// Count a record of the log if it is a warning with a code.
    fn add(&mut self, record: &Value) {
        let warn = record
            .get("lvl")
            .and_then(Value::as_str)
            .is_some_and(|l| l.eq_ignore_ascii_case("warn") || l.eq_ignore_ascii_case("warning"));
        let Some(code) = record.get("code").and_then(Value::as_str).filter(|_| warn) else {
            return;
        };
        let message = record.get("msg").and_then(Value::as_str).unwrap_or("");
        match self.codes.iter_mut().find(|(c, ..)| c == code) {
            Some(entry) => entry.1 += 1,
            None => self.codes.push((code.to_string(), 1, message.to_string())),
        }
    }

    /// The warnings to show the user, once per code.
    fn shown(&self) -> Vec<String> {
        SHOWN_WARNINGS
            .iter()
            .filter_map(|(code, text)| {
                let (_, count, _) = self.codes.iter().find(|(c, ..)| c == code)?;
                let times = if *count > 1 {
                    format!(" ({count} times)")
                } else {
                    String::new()
                };
                Some(format!("truehdd: {text}{times}."))
            })
            .collect()
    }

    /// `code ×count: first message` of every code, for the log.
    fn summary(&self) -> Option<Stream> {
        if self.codes.is_empty() {
            return None;
        }
        let mut stream = Stream::new("truehdd warnings");
        for (code, count, message) in &self.codes {
            stream.push(&format!("{code} ×{count}: {message}"));
        }
        Some(stream)
    }
}

/// What an exit code of truehdd says, when it printed no error message.
fn truehdd_exit_phrase(code: Option<i32>) -> Option<&'static str> {
    match code? {
        3 => Some("couldn't read the input"),
        4 => Some("the input is not a valid TrueHD stream"),
        5 => Some("decoding failed"),
        6 => Some("couldn't write the decoded files (disk full or no access?)"),
        _ => None,
    }
}

/// Whether the `--json` result of truehdd lists the Atmos presentation.
pub fn has_atmos_presentation(result: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(result) else {
        return false;
    };
    value
        .get("presentations")
        .and_then(Value::as_array)
        .is_some_and(|list| {
            list.iter().any(|p| {
                p.get("index").and_then(Value::as_i64) == Some(3)
                    && p.get("format").and_then(Value::as_str) == Some("damf")
            })
        })
}

/// The last component of a path of either style.
fn last_component(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The directory of a path of either style, with `/` as separator.
fn dir_of(path: &str) -> String {
    let path = path.replace('\\', "/");
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let dir = dir.trim_end_matches('/').to_string();
    if cfg!(windows) {
        dir.to_lowercase()
    } else {
        dir
    }
}

/// The paths listed by the presentations (and their segments) of the
/// `--json` result of truehdd (only presentation `index` if given).
fn listed(result: &str, index: Option<i64>) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<Value>(result) else {
        return Vec::new();
    };
    value
        .get("presentations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|p| index.is_none() || p.get("index").and_then(Value::as_i64) == index)
        .flat_map(|p| {
            let segments = p
                .get("segments")
                .and_then(Value::as_array)
                .into_iter()
                .flatten();
            std::iter::once(p).chain(segments)
        })
        .filter_map(|p| p.get("files").and_then(Value::as_array))
        .flatten()
        .filter_map(|f| f.as_str().map(str::to_string))
        .collect()
}

/// Whether the stream changes its format: truehdd then writes a part for
/// every change (`<name>_<access unit>.*`) and lists them as `segments` in
/// its `--json` result. A split is more than one segment of the Atmos
/// presentation, an Atmos presentation that starts after the beginning, or
/// another presentation next to it. The error lists the parts.
pub fn atmos_split(result: &str) -> Option<String> {
    let value: Value = serde_json::from_str(result).ok()?;
    let presentations = value.get("presentations")?.as_array()?;
    // (start, end, text) of every part, in seconds
    let mut parts: Vec<(f64, f64, String)> = Vec::new();
    let mut split = false;
    for presentation in presentations {
        let atmos = presentation.get("index").and_then(Value::as_i64) == Some(3);
        let segments: Vec<&Value> = presentation
            .get("segments")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .collect();
        if !atmos
            || segments.len() > 1
            || segments
                .first()
                .is_some_and(|s| s.get("startFrame").and_then(Value::as_u64).unwrap_or(0) > 0)
        {
            split = true;
        }
        for segment in segments {
            let start = segment
                .get("startTime")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let samples = segment.get("samples").and_then(Value::as_f64);
            let rate = segment.get("sampleRate").and_then(Value::as_f64);
            let end = match (samples, rate) {
                (Some(samples), Some(rate)) if rate > 0.0 => start + samples / rate,
                _ => start,
            };
            parts.push((start, end, segment_text(segment)));
        }
    }
    if !split {
        return None;
    }
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let list: Vec<String> = parts
        .iter()
        .map(|(start, end, text)| {
            format!(
                "{}-{} {text}",
                clock(start.round() as u64),
                clock(end.round() as u64)
            )
        })
        .collect();
    let list = if list.is_empty() {
        String::new()
    } else {
        format!(": {}", list.join(", "))
    };
    Some(format!(
        "the TrueHD stream changes its format{list}. deew stops instead of encoding only a part; check or re-rip the source."
    ))
}

/// What a segment of the `--json` result of truehdd is: `Atmos (10 bed
/// channels + 15 objects)`, `5.1 (6 channels)`.
fn segment_text(segment: &Value) -> String {
    let number = |key: &str| segment.get(key).and_then(Value::as_u64);
    let plural = |n: u64, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    if segment.get("format").and_then(Value::as_str) == Some("damf") {
        return match (number("bedChannels"), number("objects")) {
            (Some(bed), Some(objects)) => format!(
                "Atmos ({} + {})",
                plural(bed, "bed channel"),
                plural(objects, "object")
            ),
            _ => "Atmos".to_string(),
        };
    }
    match number("channels") {
        Some(channels) => {
            let name = match channels {
                1 => "mono",
                2 => "stereo",
                6 => "5.1",
                8 => "7.1",
                _ => "",
            };
            let count = plural(channels, "channel");
            if name.is_empty() {
                count
            } else {
                format!("{name} ({count})")
            }
        }
        None => "audio".to_string(),
    }
}

/// All files truehdd listed, but only those directly in `temp` (what is
/// elsewhere is never removed).
pub fn decoded_files(result: &str, temp: &str) -> Vec<String> {
    let temp = dir_of(&format!("{temp}/x"));
    let mut files: Vec<String> = Vec::new();
    for file in listed(result, None) {
        if !last_component(&file).is_empty() && dir_of(&file) == temp && !files.contains(&file) {
            files.push(file);
        }
    }
    files
}

/// Check the `--json` result of truehdd against the input: it has to have
/// decoded frames, and as much audio as the input has (when its duration is
/// known, seconds, -1 otherwise). A mismatch means truehdd read garbage.
pub fn check_decoded(result: &str, length: f64) -> Result<(), String> {
    let value: Value = serde_json::from_str(result).map_err(|e| format!("truehdd: {e}"))?;
    if value.get("frames").and_then(Value::as_u64) == Some(0) {
        return Err("truehdd decoded no frames.".to_string());
    }
    let samples = value.get("samples").and_then(Value::as_f64);
    let rate = value.get("sampleRate").and_then(Value::as_f64);
    if let (Some(samples), Some(rate)) = (samples, rate)
        && rate > 0.0
        && length > 0.0
    {
        let decoded = samples / rate;
        if (decoded - length).abs() > 1.0 {
            return Err(format!(
                "truehdd decoded only {decoded:.1} s of {length:.1} s."
            ));
        }
    }
    Ok(())
}

/// The warning for the damage truehdd reports in its `--json` result of
/// `name`: access units replaced with silence or skipped, and invalid
/// branch points. None without damage (or when the result is no JSON).
pub fn decode_damage(result: &str, name: &str) -> Option<String> {
    let value: Value = serde_json::from_str(result).ok()?;
    let count = |key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
    let units = |n: u64| format!("{n} access unit{}", if n == 1 { "" } else { "s" });
    let mut parts = Vec::new();
    let concealed = count("concealedFrames");
    if concealed > 0 {
        parts.push(format!("{} replaced with silence", units(concealed)));
    }
    let skipped = count("skippedFrames");
    if skipped > 0 {
        parts.push(format!("{skipped} skipped"));
    }
    let branches = count("invalidBranches");
    if branches > 0 {
        parts.push(format!(
            "{branches} invalid branch point{}",
            if branches == 1 { "" } else { "s" }
        ));
    }
    if parts.is_empty() {
        return None;
    }
    Some(format!(
        "truehdd found damage in {name}: {}. The output may have a gap or be slightly out of sync; check or re-rip the source.",
        parts.join(", ")
    ))
}

/// The warning for the time truehdd filled with silence (`-fg`), from the
/// `filledSamples` of its `--json` result of `name`. None when nothing was
/// filled (or the result is no JSON).
pub fn filled_gaps(result: &str, name: &str) -> Option<String> {
    let value: Value = serde_json::from_str(result).ok()?;
    let samples = value.get("filledSamples").and_then(Value::as_u64)?;
    let rate = value.get("sampleRate").and_then(Value::as_u64)?;
    if samples == 0 || rate == 0 {
        return None;
    }
    let ms = samples as f64 * 1000.0 / rate as f64;
    let amount = if format!("{ms:.1}") == "0.0" {
        "under 0.1 ms".to_string()
    } else {
        format!("{ms:.1} ms")
    };
    Some(format!(
        "truehdd filled {amount} of missing time in {name} with silence, so the rest stays in sync. If the output is out of sync, try it with -fg off."
    ))
}

/// `manifest` (the output of `dee_measure_loudness`) with the dialnorm as
/// its loudness.
pub fn manifest_with_dialnorm(manifest: &str, dialnorm: i64) -> Result<String, String> {
    let mut value: Value =
        serde_json::from_str(manifest).map_err(|e| format!("invalid loudness manifest: {e}"))?;
    let loudness = value
        .pointer_mut("/loudness_manifest/tracks/0/channel_based_loudness")
        .and_then(Value::as_object_mut)
        .filter(|entries| !entries.is_empty())
        .ok_or("unexpected loudness manifest")?;
    for entry in loudness.values_mut() {
        let entry = entry
            .as_object_mut()
            .ok_or("unexpected loudness manifest")?;
        for key in ["integrated_loudness", "integrated_speech_gated_loudness"] {
            entry.insert(key.to_string(), json!(dialnorm as f64));
        }
    }
    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Files

/// Paths DEE writes next to a TrueHD output that are not wanted: the output's
/// path with `.log.html` (DEE 6.7), `.log` and `.mll` added, and the same
/// names made of the input's name (with and without the DELAY part) in the
/// output's folder.
pub fn thd_leftovers(input: &str, output_path: &str, keep_log: bool) -> Vec<String> {
    let dir = Path::new(output_path).parent().unwrap_or(Path::new(""));
    let mut paths = Vec::new();
    for (ext, suffix) in [
        ("thd.log.html", ".log.html"),
        ("thd.log", ".log"),
        ("thd.mll", ".mll"),
    ] {
        // `-kl` keeps DEE's html log
        if keep_log && ext == "thd.log.html" {
            continue;
        }
        // every candidate goes through `join`, so the same path is never
        // spelled two ways (separators on Windows)
        let mut candidates = Vec::new();
        if let Some(file) = Path::new(output_path).file_name() {
            let name = format!("{}{suffix}", file.to_string_lossy());
            candidates.push(dir.join(name).to_string_lossy().into_owned());
        }
        for stripdelay in [true, false] {
            let name = basename(input, ext, false, false, stripdelay);
            candidates.push(dir.join(name).to_string_lossy().into_owned());
        }
        for path in candidates {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

/// Remove a file, which DEE may still hold for a moment on Windows. Returns
/// false if it could not be removed.
fn remove_file(path: &str) -> bool {
    let path = Path::new(path);
    let mut attempts = 0;
    while path.exists() && attempts < 10 {
        if std::fs::remove_file(path).is_err() {
            attempts += 1;
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    !path.exists()
}

/// Remove DEE's directory of the job (whatever the outcome, also with `-k`),
/// retrying while Windows still holds a file.
fn remove_dee_temp(job: &Job, ui: &Ui) {
    let path = Path::new(&job.dee_temp);
    let mut attempts = 0;
    while path.exists() && attempts < 10 {
        if std::fs::remove_dir_all(path).is_err() {
            attempts += 1;
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    if path.exists() {
        ui.say(&format!(
            "[bold yellow]Failed to delete:[/bold yellow] {}",
            escape(&job.dee_temp)
        ));
        events::warning(&format!("Failed to delete: {}", job.dee_temp));
    }
}

fn decoded_of(job: &Job) -> Vec<String> {
    job.decoded_files
        .lock()
        .map(|files| files.clone())
        .unwrap_or_default()
}

fn cleanup(job: &Job, options: &Options, ui: &Ui) {
    if !options.keep_temp {
        for path in job.temp_files.iter().chain(&decoded_of(job)) {
            if !remove_file(path) {
                ui.say(&format!(
                    "[bold yellow]Failed to delete:[/bold yellow] {}",
                    escape(path)
                ));
                events::warning(&format!("Failed to delete: {path}"));
            }
        }
    }
    if matches!(job.format, Format::Thd | Format::ThdAtmos) {
        for path in thd_leftovers(&job.input, &job.output_path, options.keep_log) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Remove what an interrupted job left behind: the temp files (also with `-k`,
/// a partial intermediate must not be taken for a finished one), and, once the
/// encoder had started, the partial output.
fn cleanup_interrupted(job: &Job, stages: &[StageLog], ui: &Ui) {
    let decoded = decoded_of(job);
    let mut paths: Vec<&String> = job
        .temp_files
        .iter()
        .chain(&decoded)
        // an intermediate from an earlier run was not touched
        .filter(|path| !(job.intermediate_exists && **path == job.intermediate))
        .collect();
    let encoding = stages.iter().any(|stage| stage.name == "encode");
    if encoding {
        paths.push(&job.output_path);
    }
    for path in paths {
        if !remove_file(path) {
            ui.say(&format!(
                "[bold yellow]Failed to delete:[/bold yellow] {}",
                escape(path)
            ));
            events::warning(&format!("Failed to delete: {path}"));
        }
    }
    if encoding && matches!(job.format, Format::Thd | Format::ThdAtmos) {
        for path in thd_leftovers(&job.input, &job.output_path, false) {
            remove_file(&path);
        }
    }
}

// ---------------------------------------------------------------------------
// Processes

/// A running child process that is known to [`interrupt`], so a signal can
/// stop it.
struct Tracked(Child);

impl Deref for Tracked {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.0
    }
}

impl DerefMut for Tracked {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Tracked {
    fn wait(&mut self) -> std::io::Result<ExitStatus> {
        let status = self.0.wait();
        interrupt::unregister(self.0.id());
        status
    }

    fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        let status = self.0.try_wait();
        if matches!(status, Ok(Some(_))) {
            interrupt::unregister(self.0.id());
        }
        status
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        interrupt::unregister(self.0.id());
    }
}

fn spawn(args: &[String], stdout: Stdio, stderr: Stdio) -> Result<Tracked, String> {
    spawn_with_stdin(args, Stdio::null(), stdout, stderr)
}

fn spawn_with_stdin(
    args: &[String],
    stdin: Stdio,
    stdout: Stdio,
    stderr: Stdio,
) -> Result<Tracked, String> {
    if interrupt::is_interrupted() {
        return Err("interrupted".to_string());
    }
    let mut command = Command::new(&args[0]);
    command
        .args(&args[1..])
        .stdin(stdin)
        .stdout(stdout)
        .stderr(stderr);
    if is_shim(&args[0]) {
        for name in shim_env_names(std::env::vars_os().map(|(name, _)| name)) {
            command.env_remove(name);
        }
    }
    interrupt::isolate(&mut command);
    let child = command
        .spawn()
        .map_err(|e| format!("failed to run {}: {e}", args[0]))?;
    interrupt::register(&child);
    Ok(Tracked(child))
}

/// The line of a failed tool's stderr that tells the reason: the last one,
/// but dee_shim's usage errors (clap) are `error: <message>` followed by
/// hints and a usage block, so its first `error:` line is the message.
fn stderr_detail(lines: &[String], shim: bool) -> Option<String> {
    if shim
        && let Some(message) = lines
            .iter()
            .find_map(|line| {
                let line = line.trim();
                let prefix = line.get(..6)?;
                prefix
                    .eq_ignore_ascii_case("error:")
                    .then(|| line[6..].trim().to_string())
            })
            .filter(|m| !m.is_empty())
    {
        return Some(message);
    }
    lines.last().cloned()
}

/// Whether the program is `dee_shim` (with or without `.exe`).
fn is_shim(program: &str) -> bool {
    let name = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    name == "dee_shim" || name == "dee_shim.exe"
}

/// The environment variables dee_shim must not inherit: its logging
/// settings (they apply when the command line has no matching option) and
/// its internal `DEE_SHIM_*` names.
fn shim_env_names(names: impl Iterator<Item = std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    names
        .filter(|name| {
            let upper = name.to_string_lossy().to_uppercase();
            matches!(
                upper.as_str(),
                "DSHIM_LOG" | "DSHIM_LOG_LEVEL" | "DSHIM_LOG_FORMAT" | "RUST_LOG"
            ) || upper.starts_with("DEE_SHIM_")
        })
        .collect()
}

/// `<tool> failed (exit code N): <detail>`
pub fn failure_message(tool: &str, status: ExitStatus, detail: Option<&str>) -> String {
    let code = status.code().map_or_else(
        || "terminated by a signal".to_string(),
        |c| format!("exit code {c}"),
    );
    match detail.map(str::trim).filter(|d| !d.is_empty()) {
        Some(detail) => format!("{tool} failed ({code}): {detail}"),
        None => format!("{tool} failed ({code})"),
    }
}

/// Read the lines of `reader` on another thread (without colors, progress
/// collapsed, see [`Stream`]).
fn drain_stream<R: Read + Send + 'static>(reader: R, label: &str) -> JoinHandle<Stream> {
    let label = label.to_string();
    std::thread::spawn(move || {
        let mut stream = Stream::new(&label);
        for_each_line(reader, |line| stream.push(line));
        stream
    })
}

/// Like [`drain_stream`] for the stderr of a piped ffmpeg: also keeps its
/// latest position (seconds, as f64 bits) in `progress`.
fn drain_ffmpeg<R: Read + Send + 'static>(
    reader: R,
    progress: Arc<AtomicU64>,
) -> JoinHandle<Stream> {
    std::thread::spawn(move || {
        let mut stream = Stream::new("ffmpeg stderr");
        for_each_line(reader, |line| {
            if let Some(seconds) = ffmpeg_seconds(line) {
                progress.store(seconds.to_bits(), Ordering::Relaxed);
            }
            stream.push(line);
        });
        stream
    })
}

fn joined(handle: JoinHandle<Stream>) -> Stream {
    handle.join().unwrap_or_default()
}

/// ffmpeg: converts the input to the intermediate wav.
fn run_ffmpeg(job: &Job, bar: &Bar, log: &mut StageLog) -> Result<(), String> {
    let mut child = spawn(&job.ffmpeg_args, Stdio::null(), Stdio::piped())?;
    let stderr = child.stderr.take().expect("piped stderr");
    bar.describe(Stage::Ffmpeg, None);
    let mut last_message = String::new();
    let mut last_error: Option<String> = None;
    if job.length == -1.0 {
        bar.indeterminate();
    } else {
        bar.percent(0.0);
    }
    let captured = log.stream("stderr");
    for_each_line(stderr, |line| {
        log.line(captured, line);
        if line.contains("time=") {
            if job.length != -1.0
                && let Some(percent) = ffmpeg_percent(line, job.length)
            {
                bar.percent(percent);
            }
        } else {
            last_message = line.trim().to_string();
            if is_ffmpeg_error(line) {
                last_error = Some(last_message.clone());
            }
        }
    });
    let status = child.wait().map_err(|e| format!("ffmpeg: {e}"))?;
    log.exit = status.code();
    if !status.success() {
        let detail = ffmpeg_detail(last_error.as_deref(), Some(&last_message), &temp_of(job));
        return Err(failure_message("ffmpeg", status, Some(&detail)));
    }
    bar.percent(100.0);
    std::thread::sleep(Duration::from_millis(500));
    Ok(())
}

/// The ffmpeg that copies a track into the stdin of a decoder, after the
/// decoder ended: if it failed (`decoder_ok` is false) ffmpeg would hang on
/// the closed pipe, so it is killed. Its log goes into `log`; `Some(message)`
/// is its failure, when the decoder did not fail first.
fn finish_feeder(
    mut ffmpeg: Option<Tracked>,
    ffmpeg_log: Option<JoinHandle<Stream>>,
    decoder_ok: bool,
    job: &Job,
    log: &mut StageLog,
) -> Result<Option<String>, String> {
    let mut failure = None;
    if let Some(ff) = ffmpeg.as_mut() {
        let killed = !decoder_ok;
        if killed {
            let _ = ff.kill();
        }
        let ffmpeg_status = ff.wait().map_err(|e| format!("ffmpeg: {e}"))?;
        let mut ffmpeg_stream = ffmpeg_log.map(joined).unwrap_or_default();
        ffmpeg_stream.push(&match ffmpeg_status.code() {
            Some(code) => format!("exit code {code}{}", if killed { " (killed)" } else { "" }),
            None => "terminated by a signal".to_string(),
        });
        if !killed && !ffmpeg_status.success() {
            // the last line is the exit code just pushed
            let logged = &ffmpeg_stream.lines[..ffmpeg_stream.lines.len().saturating_sub(1)];
            let detail = ffmpeg_detail(
                logged
                    .iter()
                    .rev()
                    .map(String::as_str)
                    .find(|l| is_ffmpeg_error(l)),
                logged.last().map(String::as_str),
                &temp_of(job),
            );
            failure = Some(failure_message("ffmpeg", ffmpeg_status, Some(&detail)));
        }
        log.streams.push(ffmpeg_stream);
    }
    Ok(failure)
}

/// ffmpeg | truehdd: decodes the Atmos presentation of the input. truehdd
/// logs JSON on its stderr: progress records, the error that ends it, and
/// warnings (see [`TruehddWarnings`]).
fn run_decode(job: &Job, bar: &Bar, ui: &Ui, log: &mut StageLog) -> Result<(), String> {
    // ffmpeg copies the TrueHD track (of a container or a raw stream) into
    // the stdin of truehdd, which reads raw streams only.
    let mut ffmpeg = if job.ffmpeg_args.is_empty() {
        None
    } else {
        Some(spawn(&job.ffmpeg_args, Stdio::piped(), Stdio::piped())?)
    };
    let (stdin, ffmpeg_log) = match ffmpeg.as_mut() {
        Some(ff) => (
            Stdio::from(ff.stdout.take().expect("piped stdout")),
            Some(drain_stream(
                ff.stderr.take().expect("piped stderr"),
                "ffmpeg stderr",
            )),
        ),
        None => (Stdio::null(), None),
    };
    let mut child = match spawn_with_stdin(&job.decode_args, stdin, Stdio::piped(), Stdio::piped())
    {
        Ok(child) => child,
        Err(e) => {
            if let Some(ff) = ffmpeg.as_mut() {
                let _ = ff.kill();
                let _ = ff.wait();
            }
            return Err(e);
        }
    };
    let mut stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    bar.describe(Stage::Decode, None);
    // The total is known from the start with a duration, else as soon as
    // truehdd has counted the frames.
    if job.length > 0.0 {
        bar.percent(0.0);
    } else {
        bar.indeterminate();
    }

    // the latest progress (percent as f64 bits, NaN: unknown)
    let progress = Arc::new(AtomicU64::new(f64::NAN.to_bits()));
    let length = job.length;
    let truehdd_log = {
        let progress = progress.clone();
        std::thread::spawn(move || {
            let mut stream = Stream::new("truehdd stderr");
            let mut errors = Vec::<String>::new();
            let mut warnings = TruehddWarnings::default();
            for_each_line(stderr, |line| {
                let record = serde_json::from_str::<Value>(line.trim()).ok();
                // progress records are not kept in the log
                if let Some(record) = record
                    .as_ref()
                    .filter(|r| r.get("event").and_then(Value::as_str) == Some("progress"))
                {
                    if let Some(percent) = truehdd_progress(record, length) {
                        progress.store(percent.to_bits(), Ordering::Relaxed);
                    }
                    return;
                }
                if let Some(record) = &record {
                    warnings.add(record);
                }
                stream.push(line);
                if let Some(message) = truehdd_error(line) {
                    errors.push(message);
                }
            });
            (stream, errors, warnings)
        })
    };
    let result = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });

    // truehdd logs its progress, the thread above keeps the latest
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let percent = f64::from_bits(progress.load(Ordering::Relaxed));
                if !percent.is_nan() {
                    bar.percent(percent);
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => {
                if let Some(ff) = ffmpeg.as_mut() {
                    let _ = ff.kill();
                    let _ = ff.wait();
                }
                return Err(format!("truehdd: {e}"));
            }
        }
    };
    let (truehdd_log, errors, warnings) = truehdd_log.join().unwrap_or_default();
    let result = result.join().unwrap_or_default();
    log.exit = status.code();

    // If truehdd gave up, ffmpeg would hang on the closed pipe.
    let ffmpeg_failure = finish_feeder(ffmpeg, ffmpeg_log, status.success(), job, log)?;
    log.streams.push(truehdd_log);
    log.streams.extend(warnings.summary());
    let mut stdout_stream = Stream::new("truehdd stdout");
    stdout_stream.push(&result);
    log.streams.push(stdout_stream);
    if let Ok(mut files) = job.decoded_files.lock() {
        *files = decoded_files(&result, &temp_of(job));
    }
    if let Some(message) = ffmpeg_failure {
        return Err(message);
    }
    if !status.success() {
        return Err(failure_message(
            "truehdd",
            status,
            errors
                .last()
                .map(String::as_str)
                .or_else(|| truehdd_exit_phrase(status.code())),
        ));
    }
    if !has_atmos_presentation(&result) {
        return Err("the input has no Atmos presentation.".to_string());
    }
    if let Some(message) = atmos_split(&result) {
        return Err(message);
    }
    check_decoded(&result, job.length)?;
    if !Path::new(&job.intermediate).exists() {
        return Err("truehdd failed: no .atmos file was written.".to_string());
    }
    if let Some(message) = decode_damage(&result, last_component(&job.input)) {
        warn_job(&message, ui, log);
    }
    if let Some(message) = filled_gaps(&result, last_component(&job.input)) {
        warn_job(&message, ui, log);
    }
    for message in warnings.shown() {
        warn_job(&message, ui, log);
    }
    bar.percent(100.0);
    Ok(())
}

/// Show a warning of a job (on screen, in the events and in the report).
fn warn_job(message: &str, ui: &Ui, log: &mut StageLog) {
    log.warnings.push(message.to_string());
    events::warning(message);
    ui.say(&format!(
        "[bold yellow]WARNING:[/bold yellow] {}",
        escape(message)
    ));
}

/// ffmpeg | harletty: decodes the DTS:X or Auro-3D presentation of the input
/// into the same `.atmos` master set truehdd writes. harletty has no result
/// on its stdout, so the decoded `.atmos.audio` (a CAF) says how far it is
/// and how much it decoded; its JSON log on stderr has the errors and the
/// warnings.
fn run_harletty_decode(
    job: &Job,
    experimental: Option<&str>,
    check_length: bool,
    bar: &Bar,
    ui: &Ui,
    log: &mut StageLog,
) -> Result<(), String> {
    // ffmpeg copies the DTS track of a container into the stdin of harletty
    // (a raw .dts is read directly)
    let mut ffmpeg = if job.ffmpeg_args.is_empty() {
        None
    } else {
        Some(spawn(&job.ffmpeg_args, Stdio::piped(), Stdio::piped())?)
    };
    let (stdin, ffmpeg_log) = match ffmpeg.as_mut() {
        Some(ff) => (
            Stdio::from(ff.stdout.take().expect("piped stdout")),
            Some(drain_stream(
                ff.stderr.take().expect("piped stderr"),
                "ffmpeg stderr",
            )),
        ),
        None => (Stdio::null(), None),
    };
    let mut child = match spawn_with_stdin(&job.decode_args, stdin, Stdio::null(), Stdio::piped()) {
        Ok(child) => child,
        Err(e) => {
            if let Some(ff) = ffmpeg.as_mut() {
                let _ = ff.kill();
                let _ = ff.wait();
            }
            return Err(e);
        }
    };
    let stderr = child.stderr.take().expect("piped stderr");
    bar.set_decoder("harletty");
    bar.describe(Stage::Decode, None);
    if let Some(message) = experimental {
        warn_job(message, ui, log);
    }
    // the total is the duration of the input, if it is known
    if job.length > 0.0 {
        bar.percent(0.0);
    } else {
        bar.indeterminate();
    }

    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let warnings = Arc::new(Mutex::new(Vec::<String>::new()));
    let harletty_log = {
        let (errors, warnings) = (errors.clone(), warnings.clone());
        std::thread::spawn(move || {
            let mut stream = Stream::new("harletty stderr");
            for_each_line(stderr, |line| {
                stream.push(line);
                match harletty::classify(line) {
                    harletty::LogLine::Error(message) => {
                        errors.lock().expect("errors").push(message);
                    }
                    harletty::LogLine::Warn(message) => {
                        warnings.lock().expect("warnings").push(message);
                    }
                    harletty::LogLine::Other => {}
                }
            });
            stream
        })
    };

    // harletty prints no progress to a pipe: the size of the decoded audio
    // tells how far it is
    let audio_path = format!("{}.audio", job.intermediate);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if let Some(percent) =
                    harletty::decode_percent(harletty::read_audio(&audio_path), job.length)
                {
                    bar.percent(percent);
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(e) => {
                if let Some(ff) = ffmpeg.as_mut() {
                    let _ = ff.kill();
                    let _ = ff.wait();
                }
                return Err(format!("harletty: {e}"));
            }
        }
    };
    let harletty_log = harletty_log.join().unwrap_or_default();
    log.exit = status.code();
    let ffmpeg_failure = finish_feeder(ffmpeg, ffmpeg_log, status.success(), job, log)?;
    log.streams.push(harletty_log);
    if let Some(message) = ffmpeg_failure {
        return Err(message);
    }
    if !status.success() {
        let errors = errors.lock().expect("errors");
        return Err(failure_message(
            "harletty",
            status,
            errors
                .last()
                .map(String::as_str)
                .or_else(|| harletty::exit_phrase(status.code())),
        ));
    }
    if !Path::new(&job.intermediate).exists() {
        return Err("harletty failed: no .atmos file was written.".to_string());
    }
    harletty::check_decoded(harletty::read_audio(&audio_path), job.length, check_length)?;
    let warnings = warnings.lock().expect("warnings");
    if let Some(message) = harletty::warning_text(last_component(&job.input), &warnings) {
        warn_job(&message, ui, log);
    }
    bar.percent(100.0);
    Ok(())
}

/// The warning of DEE on Windows, where a named pipe looks like a file to it
/// and `streaming=1` of the input format differs from what it deduced. The
/// option is needed and the warning means nothing.
fn is_streaming_notice(message: &str) -> bool {
    message.contains("'streaming'") && message.contains("does not match value deduced")
}

/// ffmpeg of a piped job: its audio goes into the DEE tool (see [`pipe`]).
struct Feeder {
    /// Shared with the watcher that stops DEE when ffmpeg fails.
    ffmpeg: Arc<Mutex<Tracked>>,
    stderr: Option<JoinHandle<Stream>>,
    /// ffmpeg's latest position in seconds (f64 bits).
    progress: Arc<AtomicU64>,
}

impl Feeder {
    fn ffmpeg(&self) -> MutexGuard<'_, Tracked> {
        self.ffmpeg.lock().expect("ffmpeg")
    }
}

impl Drop for Feeder {
    /// ffmpeg must not outlive an early return of the DEE step.
    fn drop(&mut self) {
        let mut ffmpeg = self.ffmpeg();
        if matches!(ffmpeg.try_wait(), Ok(None)) {
            let _ = ffmpeg.kill();
            let _ = ffmpeg.wait();
        }
    }
}

/// How long DEE has to create the pipe on Windows.
const PIPE_OPEN_SECONDS: u64 = 30;
/// How long ffmpeg may take to end once DEE has finished reading.
const FFMPEG_END_SECONDS: u64 = 10;

/// Whether the log of an ffmpeg that failed says that its output was closed:
/// the DEE tool went away, which is not ffmpeg's own error.
pub fn is_pipe_closed(lines: &[String]) -> bool {
    lines.iter().rev().take(10).any(|line| {
        let line = line.to_lowercase();
        line.contains("broken pipe")
            || line.contains("error muxing")
            || line.contains("error writing trailer")
    })
}

/// `ffmpeg failed (exit code N): <detail>` from its log.
fn ffmpeg_failure(lines: &[String], status: ExitStatus, temp: &str) -> String {
    let detail = ffmpeg_detail(
        lines
            .iter()
            .rev()
            .map(String::as_str)
            .find(|l| is_ffmpeg_error(l)),
        lines
            .iter()
            .rev()
            .map(String::as_str)
            .find(|l| !l.contains("time=")),
        temp,
    );
    failure_message("ffmpeg", status, Some(&detail))
}

/// Start ffmpeg of a piped job. On Unix its stdout is returned, for the
/// stdin of the DEE tool; on Windows it writes to the pipe of DEE.
fn start_feeder(job: &Job) -> Result<(Feeder, Option<ChildStdout>), String> {
    let stdout = if pipe::NAMED {
        Stdio::null()
    } else {
        Stdio::piped()
    };
    let mut ffmpeg = spawn(&job.ffmpeg_args, stdout, Stdio::piped())?;
    let out = ffmpeg.stdout.take();
    let progress = Arc::new(AtomicU64::new(0f64.to_bits()));
    let stderr = drain_ffmpeg(
        ffmpeg.stderr.take().expect("piped stderr"),
        progress.clone(),
    );
    let feeder = Feeder {
        ffmpeg: Arc::new(Mutex::new(ffmpeg)),
        stderr: Some(stderr),
        progress,
    };
    Ok((feeder, out))
}

/// How the wait for the pipe of DEE ended.
enum PipeWait {
    /// The pipe exists.
    Ready,
    /// DEE ended without creating it (its own error is the reason), or a
    /// signal came.
    Gone,
    /// DEE did not create it in time.
    TimedOut,
}

/// Windows: wait until DEE has created its pipe, without opening it.
fn wait_for_pipe(child: &mut Tracked, pipe: &str) -> PipeWait {
    let deadline = Instant::now() + Duration::from_secs(PIPE_OPEN_SECONDS);
    loop {
        if pipe::exists(pipe) {
            return PipeWait::Ready;
        }
        if interrupt::is_interrupted() || !matches!(child.try_wait(), Ok(None)) {
            return PipeWait::Gone;
        }
        if Instant::now() >= deadline {
            return PipeWait::TimedOut;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Windows: stop DEE as soon as ffmpeg has failed. It never opens the pipe
/// when it fails early (an input it cannot read), and DEE would wait for ever.
fn watch_ffmpeg(
    ffmpeg: Arc<Mutex<Tracked>>,
    dee_pid: u32,
    dee_exited: Arc<AtomicBool>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        while !dee_exited.load(Ordering::SeqCst) {
            let status = ffmpeg.lock().expect("ffmpeg").try_wait();
            match status {
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Ok(Some(status)) if !status.success() => {
                    if !dee_exited.load(Ordering::SeqCst) {
                        interrupt::kill_tree(dee_pid);
                    }
                    return;
                }
                _ => return,
            }
        }
    })
}

/// The DEE tool has ended: wait for ffmpeg (or stop it) and keep its log.
/// The result is ffmpeg's failure if that is the reason the job failed.
/// `dee_ok`: DEE ended successfully.
fn end_feeder(
    mut feeder: Feeder,
    dee_ok: bool,
    job: &Job,
    log: &mut StageLog,
    learned: &Mutex<Option<f64>>,
) -> Option<String> {
    let mut killed = false;
    let mut status = feeder.ffmpeg().try_wait().ok().flatten();
    if status.is_none() {
        // DEE has read what it wanted, so ffmpeg is about to end; if DEE
        // failed, ffmpeg has nobody to write to
        let patience = if dee_ok {
            Duration::from_secs(FFMPEG_END_SECONDS)
        } else {
            Duration::ZERO
        };
        let deadline = Instant::now() + patience;
        while status.is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            status = feeder.ffmpeg().try_wait().ok().flatten();
        }
        if status.is_none() {
            let mut ffmpeg = feeder.ffmpeg();
            let _ = ffmpeg.kill();
            killed = true;
            status = ffmpeg.wait().ok();
        }
    }
    let mut stream = feeder.stderr.take().map(joined).unwrap_or_default();
    let status = status?;
    if status.success() && !killed {
        // the position ffmpeg ended at is the length of the source
        let seconds = f64::from_bits(feeder.progress.load(Ordering::Relaxed));
        if seconds > 0.0 {
            *learned.lock().expect("learned length") = Some(seconds);
        }
    }
    let lines = stream.lines.clone();
    stream.push(&match status.code() {
        Some(code) => format!("exit code {code}{}", if killed { " (killed)" } else { "" }),
        None => "terminated by a signal".to_string(),
    });
    log.streams.push(stream);
    if status.success() {
        return None;
    }
    if killed {
        return dee_ok.then(|| "ffmpeg failed: it did not end after DEE finished.".to_string());
    }
    // a failed DEE closes the pipe, which makes ffmpeg fail too
    if !dee_ok && is_pipe_closed(&lines) {
        return None;
    }
    Some(ffmpeg_failure(&lines, status, &temp_of(job)))
}

/// One run of a DEE tool.
struct Phase<'a> {
    args: &'a [String],
    /// The stage until the tool says otherwise.
    stage: Stage,
    /// Where the first of two steps ends.
    first: FirstStep,
    /// The dialnorm shown, when DEE does not measure it.
    db: Option<i64>,
    /// Show the gating and the speech share next to the loudness.
    details: bool,
    /// The job whose ffmpeg feeds this tool through the pipe.
    input: Option<&'a Job>,
    /// The length a finished piped ffmpeg learned (of this phase, or of an
    /// earlier phase of the job), for a source of unknown duration.
    learned: &'a Mutex<Option<f64>>,
}

/// What DEE printed next to the loudness.
#[derive(Debug, Clone, Copy, Default)]
struct Extra {
    gating: Option<Gating>,
    speech: Option<i64>,
    program: Option<i64>,
    lra: Option<i64>,
    true_peak: Option<i64>,
}

/// The loudness shown and logged, once the measurement is in.
fn refresh(measured: Option<i64>, extra: &Extra, shown: &mut Option<Level>, log: &mut StageLog) {
    if let Some(db) = measured {
        let level = Level {
            db,
            gating: extra.gating,
            speech: extra.speech,
            program: extra.program,
            lra: extra.lra,
            true_peak: extra.true_peak,
        };
        *shown = Some(level);
        log.measured = Some(level);
    }
}

/// Run a DEE tool (also through dee_shim) and follow its output.
fn run_dee(phase: &Phase, bar: &Bar, ui: &Ui, log: &mut StageLog) -> Result<(), String> {
    let tool = file_name(&phase.args[0]);
    let piped = phase
        .input
        .and_then(|job| Some((job, job.pipe.as_deref()?)));
    // Unix: ffmpeg starts first, its stdout is the stdin of DEE
    let (mut feeder, stdin) = match piped {
        Some((job, _)) if !pipe::NAMED => {
            let (feeder, out) = start_feeder(job)?;
            (Some(feeder), out.map_or_else(Stdio::null, Stdio::from))
        }
        _ => (None, Stdio::null()),
    };
    let mut child = spawn_with_stdin(phase.args, stdin, Stdio::piped(), Stdio::piped())?;
    // Windows: DEE creates the pipe first, ffmpeg writes to it once it exists
    let mut no_reader = false;
    if let Some((job, pipe)) = piped.filter(|_| pipe::NAMED) {
        match wait_for_pipe(&mut child, pipe) {
            PipeWait::Ready => match start_feeder(job) {
                Ok((started, _)) => feeder = Some(started),
                Err(message) => {
                    interrupt::kill_tree(child.id());
                    let _ = child.wait();
                    return Err(message);
                }
            },
            PipeWait::Gone => {}
            PipeWait::TimedOut => {
                no_reader = true;
                interrupt::kill_tree(child.id());
            }
        }
    }
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = drain_stream(child.stderr.take().expect("piped stderr"), "stderr");
    let mut stage = phase.stage;
    let mut db = phase.db.map(Level::new);
    let mut errors: Vec<String> = Vec::new();
    let exited = Arc::new(AtomicBool::new(false));
    let watchdog = feeder
        .as_ref()
        .filter(|_| pipe::NAMED)
        .map(|f| watch_ffmpeg(f.ffmpeg.clone(), child.id(), exited.clone()));
    let mut measured = None;
    let mut extra = Extra::default();
    // the last line of stdout that is none of the output the parser knows
    let mut last_other: Option<String> = None;
    bar.describe(stage, db);
    let mut map = StepMap::new(stage, phase.first);
    show(bar, map.initial());
    let mut parser = if phase.details {
        DeeParser::unclamped()
    } else {
        DeeParser::new()
    };
    let captured = log.stream("stdout");
    // piped: DEE's own progress is useless, a ticker follows ffmpeg (while
    // DEE reads) or the output file (while it encodes the kept copy)
    let writing = AtomicBool::new(false);
    let finished = AtomicBool::new(false);
    let ffmpeg_state = feeder
        .as_ref()
        .map(|f| (f.progress.clone(), f.ffmpeg.clone()));
    std::thread::scope(|scope| {
        if let (Some((job, _)), Some((ffmpeg_progress, ffmpeg))) = (piped, ffmpeg_state) {
            let (writing, finished) = (&writing, &finished);
            scope.spawn(move || {
                while !finished.load(Ordering::SeqCst) {
                    let step = if writing.load(Ordering::SeqCst) {
                        PipeStep::Writing
                    } else {
                        PipeStep::Reading
                    };
                    let seconds = f64::from_bits(ffmpeg_progress.load(Ordering::Relaxed));
                    let carried = *phase.learned.lock().expect("learned length");
                    // a finished ffmpeg has read the whole source: its position is the length
                    let own = (step == PipeStep::Writing
                        && ffmpeg
                            .lock()
                            .expect("ffmpeg")
                            .try_wait()
                            .ok()
                            .flatten()
                            .is_some_and(|status| status.success()))
                    .then_some(seconds);
                    let length = effective_length(job.length, carried, own);
                    let size = (step == PipeStep::Writing)
                        .then(|| std::fs::metadata(&job.output_path).ok().map(|m| m.len()))
                        .flatten();
                    show(bar, piped_shown(step, seconds, size, job.bitrate, length));
                    std::thread::sleep(Duration::from_millis(200));
                }
            });
        }
        for_each_line(stdout, |line| {
            log.line(captured, line);
            let events = parser.feed(line);
            if events.is_empty() && !DeeParser::recognizes(line) {
                let plain = crate::deewlog::strip_ansi(line);
                if !plain.trim().is_empty() {
                    last_other = Some(plain.trim().to_string());
                }
            }
            for event in events {
                match event {
                    DeeEvent::Step(next) => {
                        writing.store(
                            piped.is_some() && stage == Stage::Measure && next == Stage::Encode,
                            Ordering::SeqCst,
                        );
                        stage = next;
                        bar.describe(stage, db);
                        show(bar, map.step(stage));
                    }
                    DeeEvent::Measured(value) => {
                        measured = Some(value);
                        refresh(measured, &extra, &mut db, log);
                        bar.describe(stage, db);
                    }
                    DeeEvent::Gating(value) => {
                        extra.gating = phase.details.then_some(value);
                        refresh(measured, &extra, &mut db, log);
                        bar.describe(stage, db);
                    }
                    DeeEvent::Speech(value) => {
                        extra.speech = phase.details.then_some(value);
                        refresh(measured, &extra, &mut db, log);
                        bar.describe(stage, db);
                    }
                    DeeEvent::Program(value) => {
                        extra.program = phase.details.then_some(value);
                        refresh(measured, &extra, &mut db, log);
                        bar.describe(stage, db);
                    }
                    DeeEvent::Range(value) => {
                        extra.lra = phase.details.then_some(value);
                        refresh(measured, &extra, &mut db, log);
                        bar.describe(stage, db);
                    }
                    DeeEvent::TruePeak(value) => {
                        extra.true_peak = phase.details.then_some(value);
                        refresh(measured, &extra, &mut db, log);
                        bar.describe(stage, db);
                    }
                    DeeEvent::Progress(_) if piped.is_some() => {}
                    DeeEvent::Progress(percent) => show(bar, map.progress(percent)),
                    DeeEvent::Error(message) => errors.push(message),
                    DeeEvent::Warning(message)
                        if phase.input.is_some() && is_streaming_notice(&message) => {}
                    DeeEvent::Warning(message) => {
                        log.warnings.push(message.clone());
                        events::warning(&message);
                        ui.say(&format!(
                            "[bold yellow]WARNING:[/bold yellow] {}",
                            escape(&message)
                        ));
                    }
                }
            }
        });
        finished.store(true, Ordering::SeqCst);
    });
    let status = child.wait().map_err(|e| format!("{tool}: {e}"))?;
    exited.store(true, Ordering::SeqCst);
    if let Some(watchdog) = watchdog {
        let _ = watchdog.join();
    }
    let stderr = joined(stderr);
    log.exit = status.code();
    let ffmpeg_failure = match (feeder.take(), phase.input) {
        (Some(feeder), Some(job)) => end_feeder(feeder, status.success(), job, log, phase.learned),
        _ => None,
    };
    let detail = errors
        .last()
        .cloned()
        .or_else(|| stderr_detail(&stderr.lines, is_shim(&phase.args[0])))
        .or(last_other);
    log.streams.push(stderr);
    if no_reader {
        return Err(format!(
            "{tool} did not open the input pipe within {PIPE_OPEN_SECONDS} seconds."
        ));
    }
    if let Some(message) = ffmpeg_failure {
        // ffmpeg's error is the reason, DEE only complains about short input
        return Err(message);
    }
    if !status.success() {
        return Err(failure_message(tool, status, detail.as_deref()));
    }
    bar.percent(100.0);
    Ok(())
}

/// Set the custom dialnorm in the manifest the measurement wrote.
fn apply_dialnorm(path: &str, dialnorm: i64) -> Result<(), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read the loudness manifest {path}: {e}"))?;
    let text = manifest_with_dialnorm(&text, dialnorm)?;
    std::fs::write(path, text).map_err(|e| format!("failed to write {path}: {e}"))
}

/// Run one stage and keep its log, also when it failed.
fn staged(
    stages: &mut Vec<StageLog>,
    name: &'static str,
    commands: &[&[String]],
    enabled: bool,
    run: impl FnOnce(&mut StageLog) -> Result<(), String>,
) -> Result<(), String> {
    let mut stage = StageLog::new(name, commands, enabled);
    let result = run(&mut stage);
    stage.finish();
    stages.push(stage);
    result
}

/// The commands of a stage for its log: the piped ffmpeg goes before the DEE tool.
fn commands<'a>(job: &'a Job, dee: &'a [String]) -> Vec<&'a [String]> {
    let mut commands = Vec::new();
    if job.pipe.is_some() {
        commands.push(&job.ffmpeg_args[..]);
    }
    commands.push(dee);
    commands
}

fn run_stages(job: &Job, bar: &Bar, ui: &Ui, stages: &mut Vec<StageLog>) -> Result<(), String> {
    let on = job.log.is_some();
    if !job.intermediate_exists && job.pipe.is_none() {
        if !job.decode_args.is_empty() {
            let mut commands = vec![&job.decode_args[..]];
            if !job.ffmpeg_args.is_empty() {
                commands.insert(0, &job.ffmpeg_args[..]);
            }
            staged(stages, "decode", &commands, on, |log| match &job.decoder {
                Decoder::Truehdd => run_decode(job, bar, ui, log),
                Decoder::Harletty {
                    experimental,
                    check_length,
                } => run_harletty_decode(job, experimental.as_deref(), *check_length, bar, ui, log),
            })?;
        } else if !job.ffmpeg_args.is_empty() {
            staged(stages, "ffmpeg", &[&job.ffmpeg_args], on, |log| {
                run_ffmpeg(job, bar, log)
            })?;
        }
    }
    let learned = Mutex::new(None);
    let measuring = !job.measure_args.is_empty();
    let encoding = !job.encode_args.is_empty();
    if measuring {
        // A step of its own, 0 to 100 %.
        let phase = Phase {
            args: &job.measure_args,
            stage: Stage::Measure,
            first: FirstStep::EndsAt(100.0),
            db: None,
            details: job.measure_only,
            input: job.pipe.as_ref().map(|_| job),
            learned: &learned,
        };
        staged(
            stages,
            "measure",
            &commands(job, &job.measure_args),
            on,
            |log| run_dee(&phase, bar, ui, log),
        )?;
        if job.dialnorm != 0 {
            apply_dialnorm(&job.loudness_path, job.dialnorm)?;
        }
    }
    if encoding {
        // DEE only measures itself when it got no loudness manifest, and
        // AAC and TrueHD are not measured at all, and `skip` does not measure.
        let skipped = job.skip_dialnorm.is_some()
            && matches!(job.format, Format::Dd | Format::Ddp | Format::DdpAtmos);
        let measures = !measuring && !skipped && !matches!(job.format, Format::Aac | Format::Thd);
        let phase = Phase {
            args: &job.encode_args,
            stage: if measures {
                Stage::Measure
            } else {
                Stage::Encode
            },
            first: FirstStep::of_format(job.format),
            db: job.skip_dialnorm,
            details: false,
            // a measurement before it has read the pipe already, so the
            // encode gets an ffmpeg of its own
            input: job.pipe.as_ref().map(|_| job),
            learned: &learned,
        };
        let result = staged(
            stages,
            "encode",
            &commands(job, &job.encode_args),
            on,
            |log| run_dee(&phase, bar, ui, log),
        );
        if result.is_err() && job.pipe.is_some() {
            // DEE may have finished a truncated file before ffmpeg failed
            remove_file(&job.output_path);
        }
        result?;
        if !Path::new(&job.output_path).exists() {
            return Err(format!(
                "{} failed: the output file {} was not written.",
                file_name(&job.encode_args[0]),
                job.output_path
            ));
        }
    }
    bar.percent(100.0);
    Ok(())
}

/// Write the report of a job.
fn write_log(
    job: &Job,
    spec: &LogSpec,
    started: SystemTime,
    stages: Vec<StageLog>,
    result: &Result<(), String>,
    interrupted: bool,
    ui: &Ui,
) {
    let mut output = Vec::new();
    if let Some(level) = stages.iter().find_map(|s| s.measured) {
        output.push(("Measured loudness".to_string(), level.text()));
    }
    if !job.encode_args.is_empty()
        && !interrupted
        && let Ok(meta) = std::fs::metadata(&job.output_path)
    {
        output.insert(0, ("Path".to_string(), job.output_path.clone()));
        output.insert(1, ("Size".to_string(), deewlog::format_size(meta.len())));
    }
    let warnings = stages.iter().flat_map(|s| s.warnings.clone()).collect();
    let data = LogData {
        file_name: file_name(&job.input).to_string(),
        ok: result.is_ok(),
        interrupted,
        started,
        duration: started.elapsed().unwrap_or_default().as_secs_f64(),
        deew_version: env!("CARGO_PKG_VERSION").to_string(),
        versions: spec.versions.clone(),
        input: spec.input.clone(),
        settings: spec.settings.clone(),
        stages,
        output,
        notices: spec.notices.clone(),
        warnings,
        errors: if interrupted {
            vec!["interrupted".to_string()]
        } else {
            result.as_ref().err().cloned().into_iter().collect()
        },
    };
    if let Err(e) = std::fs::write(&spec.path, deewlog::render(&data)) {
        ui.say(&format!(
            "[bold yellow]Failed to write:[/bold yellow] {}",
            escape(&format!("{}: {e}", spec.path))
        ));
        events::warning(&format!("Failed to write {}: {e}", spec.path));
    }
}

/// How a job ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// The message of the failed step.
    Failed(String),
    /// Stopped by Ctrl-C; its partial files are removed.
    Interrupted,
}

/// Encode one input.
pub fn run_job(job: &Job, options: &Options, bar: &Bar, ui: &Ui) -> Outcome {
    let started = SystemTime::now();
    bar.describe(Stage::Starting, None);
    let mut stages = Vec::new();
    if job
        .encode_args
        .iter()
        .chain(&job.measure_args)
        .any(|a| a == "--temp-dir")
    {
        let _ = std::fs::create_dir_all(&job.dee_temp);
    }
    let result = run_stages(job, bar, ui, &mut stages);
    remove_dee_temp(job, ui);
    // a job that finished before the signal came is done
    let interrupted = result.is_err() && interrupt::is_interrupted();
    if interrupted {
        cleanup_interrupted(job, &stages, ui);
    } else {
        cleanup(job, options, ui);
    }
    if let Some(spec) = job.log.as_ref().filter(|_| options.keep_log) {
        write_log(job, spec, started, stages, &result, interrupted, ui);
    }
    match result {
        Ok(()) => Outcome::Done,
        Err(_) if interrupted => Outcome::Interrupted,
        Err(message) => Outcome::Failed(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_loudness_forms() {
        let m = |line: &str| DeeParser::new().feed(line);
        assert_eq!(m("measured_loudness=-23.4"), [DeeEvent::Measured(-23)]);
        assert_eq!(m("measured_loudness=-23.6"), [DeeEvent::Measured(-24)]);
        assert_eq!(m("measured_loudness=-40"), [DeeEvent::Measured(-31)]);
        assert_eq!(m("measured_loudness=3.2"), [DeeEvent::Measured(0)]);
        assert_eq!(
            m("[Source loudness] measured_loudness=-27.0"),
            [DeeEvent::Measured(-27)]
        );
        // rounds half to even like Python
        assert_eq!(m("measured_loudness=-22.5"), [DeeEvent::Measured(-22)]);
        assert_eq!(m("measured_loudness=-23.5"), [DeeEvent::Measured(-24)]);
        assert_eq!(m("measured_loudness"), []);
        assert_eq!(m("measured_loudness=abc"), []);
    }

    #[test]
    fn parses_program_range_and_true_peak() {
        let mut p = DeeParser::unclamped();
        let l = |s: &str| format!("[2026-11-13 17:55:25.295] [Source loudness] {s}");
        assert_eq!(p.feed(&l("itu_loudness=-18.9")), [DeeEvent::Program(-189)]);
        assert_eq!(p.feed(&l("loudness_range=13.1")), [DeeEvent::Range(131)]);
        assert_eq!(p.feed(&l("sample_peak=-5.0")), []);
        assert_eq!(p.feed(&l("true_peak=-4.9")), [DeeEvent::TruePeak(-49)]);
        assert_eq!(p.feed(&l("true_peak=0.0")), [DeeEvent::TruePeak(0)]);
        assert_eq!(p.feed(&l("dialogue_loudness=-19.7")), []);
        assert!(DeeParser::recognizes(&l("true_peak=-4.9")));
        assert!(DeeParser::recognizes(&l("loudness_range=1.0")));
    }

    const SPLIT: &str = include_str!("fixtures/truehdd_result_split.json");
    const ATMOS: &str = include_str!("fixtures/truehdd_result_atmos.json");

    #[test]
    fn split_atmos_output() {
        assert_eq!(
            atmos_split(SPLIT).as_deref(),
            Some(
                "the TrueHD stream changes its format: 0:00-0:05 5.1 (6 channels), 0:05-0:25 Atmos (10 bed channels + 15 objects). deew stops instead of encoding only a part; check or re-rip the source."
            )
        );
        assert_eq!(atmos_split(ATMOS), None);
        assert_eq!(atmos_split(""), None);
        assert_eq!(atmos_split(r#"{"presentations":[]}"#), None);
        // two segments of the Atmos presentation, an Atmos start after 0
        let two = r#"{"presentations":[{"index":3,"segments":[{"startFrame":0,"startTime":0,"samples":48000,"sampleRate":48000,"format":"damf","bedChannels":1,"objects":1},{"startFrame":1200,"startTime":1,"samples":48000,"sampleRate":48000,"format":"damf","bedChannels":10,"objects":15}]}]}"#;
        assert!(atmos_split(two).expect("split").contains("0:00-0:01 Atmos (1 bed channel + 1 object), 0:01-0:02 Atmos (10 bed channels + 15 objects)"));
        let late = r#"{"presentations":[{"index":3,"segments":[{"startFrame":1200,"startTime":1,"samples":48000,"sampleRate":48000,"format":"damf"}]}]}"#;
        assert!(atmos_split(late).is_some());
    }

    #[test]
    fn dialnorm_goes_into_the_manifest() {
        let manifest = r#"{"loudness_manifest":{"version":"2.0.0","tracks":[{"id":"x",
            "source_sample_rate":48000,"channel_based_loudness":{"multichannel_5_1":{
            "integrated_loudness":-24.136349,"integrated_speech_gated_loudness":-24.136349,
            "integrated_level_gated_loudness":-22.8,"true_peaks":[-1.0]}}}]}}"#;
        let changed = manifest_with_dialnorm(manifest, -27).unwrap();
        let value: Value = serde_json::from_str(&changed).unwrap();
        let entry =
            &value["loudness_manifest"]["tracks"][0]["channel_based_loudness"]["multichannel_5_1"];
        assert_eq!(entry["integrated_loudness"], -27.0);
        assert_eq!(entry["integrated_speech_gated_loudness"], -27.0);
        // everything else stays
        assert_eq!(entry["integrated_level_gated_loudness"], -22.8);
        assert_eq!(entry["true_peaks"][0], -1.0);
        assert_eq!(value["loudness_manifest"]["tracks"][0]["id"], "x");
        // as a float
        assert!(changed.contains("-27.0"), "{changed}");

        assert!(manifest_with_dialnorm("nope", -27).is_err());
        assert!(manifest_with_dialnorm("{}", -27).is_err());
        let empty = r#"{"loudness_manifest":{"tracks":[{"channel_based_loudness":{}}]}}"#;
        assert!(manifest_with_dialnorm(empty, -27).is_err());
    }
}
