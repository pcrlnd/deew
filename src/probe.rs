//! ffprobe: argument list, output parsing and the process call.

use crate::harletty::Spatial;
use crate::master::{Master, MasterKind};
use serde_json::Value;
use std::process::{Command, Stdio};

/// Which stream `-ti` selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackIndex {
    /// `s:N`: the stream index N of the container, not the Nth audio track.
    pub stream: bool,
    pub n: usize,
    /// Written with its `a:` / `s:` prefix (shown as given).
    pub prefixed: bool,
}

impl Default for TrackIndex {
    fn default() -> Self {
        TrackIndex::audio(0)
    }
}

impl From<i64> for TrackIndex {
    /// The Nth audio track; a negative number is the first one.
    fn from(n: i64) -> Self {
        TrackIndex::audio(usize::try_from(n).unwrap_or(0))
    }
}

impl std::fmt::Display for TrackIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.stream, self.prefixed) {
            (true, _) => write!(f, "s:{}", self.n),
            (false, true) => write!(f, "a:{}", self.n),
            (false, false) => write!(f, "{}", self.n),
        }
    }
}

impl TrackIndex {
    /// The Nth audio track, written without a prefix.
    pub const fn audio(n: usize) -> Self {
        TrackIndex {
            stream: false,
            n,
            prefixed: false,
        }
    }

    /// The `-map` value.
    pub fn map_spec(&self) -> String {
        if self.stream {
            format!("0:{}", self.n)
        } else {
            format!("0:a:{}", self.n)
        }
    }

    /// The input label of a filter graph.
    pub fn filter_label(&self) -> String {
        if self.stream {
            format!("0:{}", self.n)
        } else {
            format!("a:{}", self.n)
        }
    }

    /// Parse `N`, `a:N` or `s:N` (the prefix in any case).
    pub fn parse(text: &str) -> Result<Self, TrackParseError> {
        let t = text.trim();
        let (stream, prefixed, number) = match t.split_once(':') {
            Some((prefix, rest)) => match prefix.to_ascii_lowercase().as_str() {
                "a" => (false, true, rest),
                "s" => (true, true, rest),
                _ => return Err(TrackParseError::Malformed),
            },
            None => (false, false, t),
        };
        let digits = number.strip_prefix('+').unwrap_or(number);
        let all_digits = |d: &str| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit());
        if prefixed {
            if !all_digits(number) {
                return Err(TrackParseError::Malformed);
            }
        } else if number.strip_prefix('-').is_some_and(all_digits) {
            return Err(TrackParseError::Negative);
        } else if !all_digits(digits) {
            return Err(TrackParseError::NotAnInt);
        }
        // too big for a track: saturate, nothing has that many
        let n = digits.parse::<usize>().unwrap_or(usize::MAX);
        Ok(TrackIndex {
            stream,
            n,
            prefixed,
        })
    }
}

/// Why `-ti` can't be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackParseError {
    /// A plain value that isn't an integer.
    NotAnInt,
    Negative,
    /// A prefix other than `a:` / `s:`, or no number after it.
    Malformed,
}

/// The properties of the selected audio stream that deew needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub sample_rate: i64,
    pub channels: i64,
    /// Seconds, -1 if ffprobe did not report it.
    pub duration: f64,
    /// Raw bit depth (before normalisation).
    pub bit_depth: i64,
    /// The codec is TrueHD (the only input of the Atmos formats).
    pub is_truehd: bool,
    /// `channel_layout` of the stream (empty if ffprobe has none), e.g. `5.0(side)`.
    pub channel_layout: String,
    /// `codec_name` of the stream (empty if ffprobe has none).
    pub codec: String,
    /// The input is a raw TrueHD stream (ffprobe format `truehd`), which
    /// truehdd reads directly.
    pub raw_truehd: bool,
    /// The input is a raw DTS stream (ffprobe format `dts`), which harletty
    /// reads directly.
    pub raw_dts: bool,
    /// `profile` of the stream (empty if ffprobe has none), e.g. `Dolby TrueHD + Dolby Atmos`.
    pub profile: String,
    /// The profile mentions Atmos.
    pub is_atmos: bool,
    /// The bed (`7.1`, `5.1`) that ffmpeg's `-downmix` folds the height
    /// channels of a DTS track into (`channels` and `channel_layout` are
    /// then those of the bed), `None` for a track without heights.
    pub dts_downmix: Option<&'static str>,
    /// An Atmos master (ADM BWF or DAMF) that DEE reads directly, never
    /// probed with ffprobe.
    pub master: Option<MasterKind>,
    /// The `language` tag of the stream, `None` if it has none.
    pub language: Option<String>,
    /// The `title` tag of the stream, `None` if it has none.
    pub title: Option<String>,
    /// The DTS:X or Auro-3D presentation of a DTS track, from harletty. Only
    /// asked for the Atmos formats, so `None` for anything else (see
    /// [`crate::harletty::detect`]).
    pub spatial: Option<Spatial>,
    /// What harletty said about the track, when it was asked: `None` not
    /// asked yet, `Some(None)` it found neither DTS:X nor Auro-3D. Set by the
    /// best-effort check of [`Probe::auro_candidate`] and by the detection of
    /// the Atmos formats, so harletty is run once per input.
    pub harletty_check: Option<Option<Spatial>>,
}

impl Probe {
    /// What stands in for the probe of an Atmos master: DEE takes 48 kHz,
    /// and renders a 5.1 from it for DD and DDP.
    pub fn of_master(master: Master) -> Probe {
        Probe {
            sample_rate: 48000,
            channels: 6,
            duration: master.duration.unwrap_or(-1.0),
            bit_depth: 24,
            is_truehd: false,
            channel_layout: String::new(),
            codec: master.kind.label().to_string(),
            raw_truehd: false,
            raw_dts: false,
            profile: String::new(),
            is_atmos: true,
            master: Some(master.kind),
            language: None,
            title: None,
            dts_downmix: None,
            spatial: None,
            harletty_check: None,
        }
    }
}

pub fn probe_args(ffprobe: &str, file: &str) -> Vec<String> {
    [
        ffprobe,
        "-v",
        "error",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
        file,
    ]
    .map(String::from)
    .to_vec()
}

const UNREADABLE: &str =
    "ffprobe couldn't read the audio track, try to remux it with ffmpeg or mkvmerge";

/// Why a file gave no usable audio track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    /// ffprobe failed; the reason is its last stderr line.
    Ffprobe(String),
    /// ffprobe could not be started (the io error).
    Spawn(String),
    /// No audio stream at all.
    NoAudio,
    /// Only `count` audio streams, fewer than the track index + 1.
    MissingTrack { index: usize, count: usize },
    /// `-ti s:N`: the container has only `count` streams.
    MissingStream { index: usize, count: usize },
    /// `-ti s:N`: stream N is of another type (`video`, `subtitle`, ...).
    NotAudioStream { index: usize, kind: String },
    /// Not JSON, or the chosen stream lacks the sample rate / channels.
    Unreadable,
    /// A file name that isn't valid UTF-8 (never probed).
    BadName,
    /// A DAMF whose `.atmos.audio` / `.atmos.metadata` is missing (the list of paths).
    DamfMissing(Vec<String>),
}

impl ProbeError {
    /// The reason as shown in lists.
    pub fn message(&self) -> String {
        match self {
            Self::Ffprobe(reason) => format!("ffprobe: {reason}"),
            Self::Spawn(error) => format!("failed to run ffprobe: {error}"),
            Self::NoAudio => "no audio track".into(),
            Self::MissingTrack { index, count } => {
                format!(
                    "no audio track {index} (-ti), it has {}",
                    track_range(*count)
                )
            }
            Self::MissingStream { index, count } => format!(
                "no stream {index} (-ti s:{index}), it has {count} (0-{})",
                count.saturating_sub(1)
            ),
            Self::NotAudioStream { index, kind } => {
                let article = if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
                    "an"
                } else {
                    "a"
                };
                format!("stream {index} (-ti s:{index}) is {article} {kind} stream, not audio")
            }
            Self::Unreadable => UNREADABLE.into(),
            Self::BadName => "the file name isn't valid UTF-8".into(),
            Self::DamfMissing(files) => format!(
                "the DAMF Atmos master is incomplete, it needs {}",
                files.join(", ")
            ),
        }
    }

    /// A file of a folder with this error can be left out; any other
    /// problem is an error.
    pub fn skippable(&self) -> bool {
        matches!(self, Self::NoAudio | Self::Ffprobe(_) | Self::BadName)
    }
}

/// `1 (0)` or `3 (0-2)`.
pub fn track_range(count: usize) -> String {
    if count == 1 {
        "1 (0)".into()
    } else {
        format!("{count} (0-{})", count.saturating_sub(1))
    }
}

/// ffprobe prints some numbers as JSON numbers and some as strings.
fn as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Parse the JSON printed by ffprobe: the `track_index`th audio stream
/// (0-based) of all the streams.
pub fn parse_probe(json: &str, track: impl Into<TrackIndex>) -> Result<Probe, ProbeError> {
    let track = track.into();
    let value: Value = serde_json::from_str(json).map_err(|_| ProbeError::Unreadable)?;
    let streams = value
        .get("streams")
        .and_then(Value::as_array)
        .ok_or(ProbeError::Unreadable)?;
    let audios: Vec<&Value> = streams
        .iter()
        .filter(|s| s.get("codec_type").and_then(Value::as_str) == Some("audio"))
        .collect();
    if audios.is_empty() {
        return Err(ProbeError::NoAudio);
    }
    let audio = if track.stream {
        // the `index` of a stream, its position when ffprobe gives none
        let found = streams
            .iter()
            .enumerate()
            .find(|(i, s)| s.get("index").and_then(as_i64).unwrap_or(*i as i64) == track.n as i64);
        let Some((_, stream)) = found else {
            return Err(ProbeError::MissingStream {
                index: track.n,
                count: streams.len(),
            });
        };
        let kind = stream.get("codec_type").and_then(Value::as_str);
        if kind != Some("audio") {
            return Err(ProbeError::NotAudioStream {
                index: track.n,
                kind: kind.unwrap_or("unknown").to_string(),
            });
        }
        stream
    } else {
        let Some(audio) = audios.get(track.n) else {
            return Err(ProbeError::MissingTrack {
                index: track.n,
                count: audios.len(),
            });
        };
        *audio
    };
    let sample_rate = audio
        .get("sample_rate")
        .and_then(as_i64)
        .ok_or(ProbeError::Unreadable)?;
    let channels = audio
        .get("channels")
        .and_then(as_i64)
        .ok_or(ProbeError::Unreadable)?;
    // Containers like mka often have the duration only in the format.
    let duration = audio
        .get("duration")
        .and_then(as_f64)
        .or_else(|| value.get("format")?.get("duration").and_then(as_f64))
        .filter(|d| d.is_finite())
        .unwrap_or(-1.0);
    let mut bit_depth = audio.get("bits_per_sample").and_then(as_i64).unwrap_or(0);
    if bit_depth == 0 {
        bit_depth = audio
            .get("bits_per_raw_sample")
            .and_then(as_i64)
            .unwrap_or(32);
    }
    let codec = audio
        .get("codec_name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let channel_layout = audio
        .get("channel_layout")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let profile = audio
        .get("profile")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let is_atmos = profile.contains("Atmos");
    let mut channels = channels;
    let mut channel_layout = channel_layout;
    let dts_downmix = if codec == "dts" {
        dts_bed(&channel_layout, channels)
    } else {
        None
    };
    if let Some(bed) = dts_downmix {
        channels = if bed == "7.1" { 8 } else { 6 };
        channel_layout = bed.to_string();
    }
    let is_truehd = codec == "truehd";
    let format_name = value
        .get("format")
        .and_then(|f| f.get("format_name"))
        .and_then(Value::as_str);
    let raw_truehd = format_name == Some("truehd");
    let raw_dts = format_name == Some("dts");
    Ok(Probe {
        sample_rate,
        channels,
        duration,
        bit_depth,
        is_truehd,
        channel_layout,
        codec,
        raw_truehd,
        raw_dts,
        profile,
        is_atmos,
        master: None,
        language: tag(audio, "language"),
        title: tag(audio, "title"),
        dts_downmix,
        spatial: None,
        harletty_check: None,
    })
}

/// The bed of a DTS layout with heights (`7.1.4`, `5.1.2`, or more than 8
/// channels), the layout ffmpeg's `-downmix` takes. `None` without heights.
fn dts_bed(layout: &str, channels: i64) -> Option<&'static str> {
    let parts: Vec<&str> = layout.split('.').collect();
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if parts.len() == 3 && parts.iter().all(|p| number(p)) {
        let base: i64 = parts[0].parse().ok()?;
        return Some(if base >= 7 { "7.1" } else { "5.1" });
    }
    (channels > 8).then_some("7.1")
}

impl Probe {
    /// Whether harletty is asked, best effort, if this track is Auro-3D (to
    /// show it as such): 24-bit DTS-HD MA, or 24-bit lossless PCM (see
    /// [`Probe::pcm_auro_candidate`]).
    pub fn auro_candidate(&self) -> bool {
        self.master.is_none()
            && ((self.codec == "dts"
                && self.profile.starts_with("DTS-HD MA")
                && self.bit_depth == 24)
                || self.pcm_auro_candidate())
    }

    /// A 24-bit lossless PCM track of 5.1 or 7.1 (the carriers of Auro-3D)
    /// that ffmpeg decodes bit-exactly, so `harletty --codec wav` can find
    /// Auro-3D in its low bits: FLAC, 24-bit PCM and TrueHD without Atmos.
    /// (PCM of 32 bits and ALAC / WavPack are left out: a 24-bit raw depth is
    /// not told apart, or the decode is not always integer.)
    pub fn pcm_auro_candidate(&self) -> bool {
        self.master.is_none()
            && self.bit_depth == 24
            && matches!(self.channels, 6 | 8)
            && match self.codec.as_str() {
                "flac" | "pcm_s24le" | "pcm_s24be" | "pcm_bluray" | "pcm_dvd" => true,
                "truehd" => !self.is_atmos,
                _ => false,
            }
    }

    /// The Auro-3D source harletty found in the track, if it was asked.
    pub fn auro(&self) -> Option<&Spatial> {
        self.harletty_check
            .as_ref()?
            .as_ref()
            .filter(|s| s.kind == "auro")
    }

    /// The track is DTS:X.
    pub fn is_dtsx(&self) -> bool {
        self.codec == "dts" && self.profile.contains("DTS:X")
    }
}

/// A tag of the stream (ffprobe's key case varies, e.g. `LANGUAGE` in some
/// containers), `None` if missing or blank.
fn tag(stream: &Value, key: &str) -> Option<String> {
    let value = stream
        .get("tags")?
        .as_object()?
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))?
        .1
        .as_str()?
        .trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// The reason of a failed ffprobe: the last non-empty stderr line without a
/// leading `[... @ 0x...] ` and `<file>: `.
fn stderr_reason(stderr: &str, file: &str, code: Option<i32>) -> String {
    let Some(line) = stderr.lines().map(str::trim).rfind(|l| !l.is_empty()) else {
        return format!("failed (exit code {})", code.unwrap_or(-1));
    };
    let mut reason = line;
    if reason.starts_with('[')
        && let Some(end) = reason.find("] ")
        && reason[..end].contains(" @ 0x")
    {
        reason = reason[end + 2..].trim_start();
    }
    reason = reason
        .strip_prefix(file)
        .and_then(|r| r.strip_prefix(": "))
        .unwrap_or(reason);
    reason.to_string()
}

/// Run ffprobe on `file`.
pub fn run(ffprobe: &str, track: TrackIndex, file: &str) -> Result<Probe, ProbeError> {
    let args = probe_args(ffprobe, file);
    let output = Command::new(&args[0])
        .args(&args[1..])
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| ProbeError::Spawn(e.to_string()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(ProbeError::Ffprobe(stderr_reason(
            &stderr,
            file,
            output.status.code(),
        )));
    }
    parse_probe(&String::from_utf8_lossy(&output.stdout), track)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atmos_profile() {
        let probe = |profile: &str, codec: &str| {
            let json = format!(
                r#"{{"streams":[{{"codec_type":"audio","codec_name":"{codec}","profile":"{profile}",
                "sample_rate":"48000","channels":8}}]}}"#
            );
            parse_probe(&json, 0).unwrap()
        };
        let p = probe("Dolby TrueHD + Dolby Atmos", "truehd");
        assert!(p.is_atmos && p.is_truehd);
        assert_eq!(p.profile, "Dolby TrueHD + Dolby Atmos");
        assert!(probe("Dolby Digital Plus + Dolby Atmos", "eac3").is_atmos);
        assert!(!probe("Dolby Digital Plus", "eac3").is_atmos);
        // no profile at all
        let json = r#"{"streams":[{"codec_type":"audio","codec_name":"truehd","sample_rate":"48000","channels":8}]}"#;
        let p = parse_probe(json, 0).unwrap();
        assert!(p.profile.is_empty() && !p.is_atmos);
    }
}
