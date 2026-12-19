//! ffmpeg, truehdd, harletty and DEE command lines (argument lists and the markup printed for
//! them). Everything here is pure.

use crate::config::{DdpAtmosMode, WarpMode};
use crate::error::escape;
use crate::plan::Format;
use crate::probe::TrackIndex;
use crate::tools::Shim;
use crate::util::shell_quote;

/// What the LFE slot of the intermediate wav holds. `bool` converts to it
/// (`true`: [`LfeSlot::Silent`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LfeSlot {
    /// The LFE channel of the source (silent for a 5.0 / 7.0 source).
    Source,
    /// A silent channel: the encoder can't leave the LFE out (5.1 / 7.1).
    Silent,
    /// No slot: a 5-channel wav (L R C Ls Rs) or a 7-channel one (L R C Ls Rs
    /// Lrs Rrs) for the 5.0 and 7.0 layouts of dee_shim, which read it (a wav
    /// or raw PCM, also through a pipe) with `--unpadded`.
    Dropped,
}

impl From<bool> for LfeSlot {
    fn from(silent: bool) -> Self {
        if silent { Self::Silent } else { Self::Source }
    }
}

/// Which pan filter an input needs: DEE wants the slots L R C LFE Ls Rs (Lrs
/// Rrs), where Ls/Rs are the side and Lrs/Rrs the back surrounds, whatever
/// the mask of the wav says. ffmpeg's 7.1 has the back pair first. 5.0 and 7.0
/// inputs get a silent LFE, and `silent_lfe` empties it for 5.1 and 7.1. A
/// 5.0, 7.0 or 7.1 input with [`LfeSlot::Dropped`] gets no LFE slot at all.
pub fn channel_pan(channels: i64, silent_lfe: impl Into<LfeSlot>) -> Option<String> {
    let slot = silent_lfe.into();
    match (slot, channels) {
        (LfeSlot::Dropped, 5) => {
            return Some("pan=5.0|c0=c0|c1=c1|c2=c2|c3=c3|c4=c4".to_string());
        }
        (LfeSlot::Dropped, 7) => {
            return Some("pan=7.0|c0=c0|c1=c1|c2=c2|c3=c5|c4=c6|c5=c3|c6=c4".to_string());
        }
        (LfeSlot::Dropped, 8) => {
            return Some("pan=7.0|c0=c0|c1=c1|c2=c2|c3=c6|c4=c7|c5=c4|c6=c5".to_string());
        }
        _ => {}
    }
    let silent_lfe = slot == LfeSlot::Silent;
    let lfe = if silent_lfe || [5, 7].contains(&channels) {
        "0*c0"
    } else {
        "c3"
    };
    Some(match channels {
        5 => "pan=5.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c3|c5=c4".to_string(),
        6 if silent_lfe => "pan=5.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c4|c5=c5".to_string(),
        7 => "pan=7.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c5|c5=c6|c6=c3|c7=c4".to_string(),
        8 => format!("pan=7.1|c0=c0|c1=c1|c2=c2|c3={lfe}|c4=c6|c5=c7|c6=c4|c7=c5"),
        _ => return None,
    })
}

/// The filter chain that downmixes a TrueHD input to 5.1 (`out` 6) or 2.0
/// (`out` 2) with the coefficients of DEE's own downmix (the encoder can't
/// downmix): the input channels are in ffmpeg's native order, 5.0 and 7.0
/// have no LFE. Like DEE, the stereo downmix limits the peaks of each channel
/// on its own (-0.1 dBFS, `latency=1` compensates the lookahead delay so the
/// sync stays). alimiter would link the channels, a hot left channel would
/// pull the right one down. The 5.1 downmix can't clip (its weights add up
/// to 1) and stays untouched.
pub fn downmix_chain(channels: i64, out: i64, silent_lfe: bool) -> Option<String> {
    // indices of: back/side surrounds left, right (7.x: BL BR SL SR)
    let (lfe, bl, br, sl, sr) = match channels {
        5 => (None, 3, 4, 3, 4),
        6 => (Some(3), 4, 5, 4, 5),
        7 => (None, 3, 4, 5, 6),
        8 => (Some(3), 4, 5, 6, 7),
        _ => return None,
    };
    let pan = match (out, channels) {
        (6, 7 | 8) => {
            let lfe = match lfe {
                Some(i) if !silent_lfe => format!("c{i}"),
                _ => "0*c0".to_string(),
            };
            format!(
                "pan=5.1|c0=c0|c1=c1|c2=c2|c3={lfe}|c4=0.5*c{bl}+0.5*c{sl}|c5=0.5*c{br}+0.5*c{sr}"
            )
        }
        (2, 5 | 6) => {
            format!("pan=stereo|c0=c0+0.7071*c2+0.7071*c{bl}|c1=c1+0.7071*c2+0.7071*c{br}")
        }
        (2, 7 | 8) => format!(
            "pan=stereo|c0=c0+0.7071*c2+0.3536*c{bl}+0.3536*c{sl}|c1=c1+0.7071*c2+0.3536*c{br}+0.3536*c{sr}"
        ),
        _ => return None,
    };
    let limit = "alimiter=limit=0.98855:level=0:latency=1";
    Some(if out == 2 {
        format!(
            "aformat=sample_fmts=dbl,{pan},channelsplit=channel_layout=stereo[l][r];\
[l]{limit}[ll];[r]{limit}[rr];[ll][rr]join=inputs=2:channel_layout=stereo"
        )
    } else {
        format!("aformat=sample_fmts=dbl,{pan}")
    })
}

/// The encoders that can't downmix: ffmpeg does it (TrueHD to 5.1 / 2.0, AC4
/// IMS from 7.x to its 5.1 input).
pub fn ffmpeg_downmixes(format: Format) -> bool {
    matches!(format, Format::Thd | Format::Ac4Ims)
}

/// How an input is converted to the intermediate wav. Inputs share their
/// sample rate and channels, so only the bit depth can differ between plans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPlan {
    /// Bit depth of the intermediate (32 when resampling).
    pub bit_depth: u32,
    pub map_args: Vec<String>,
    pub map_print: String,
    pub swap_args: Vec<String>,
    pub swap_print: String,
    pub resample_args: Vec<String>,
    pub resample_print: String,
    /// `-downmix BED` of a DTS track with heights: a decoder option, before `-i`.
    pub downmix_args: Vec<String>,
    pub downmix_print: String,
}

impl AudioPlan {
    /// The plan for a DTS track whose heights ffmpeg's decoder folds into
    /// `bed` (`Probe::dts_downmix`).
    pub fn with_dts_downmix(mut self, bed: Option<&str>) -> AudioPlan {
        if let Some(bed) = bed {
            self.downmix_args = strings(&["-downmix", bed]);
            self.downmix_print = format!("-downmix [bold color(231)]{bed}[/bold color(231)] ");
        }
        self
    }
}

/// Target sample rate if the input has to be resampled.
fn resample_rate(format: Format, samplerate: i64) -> Option<&'static str> {
    match format {
        Format::Dd | Format::Ddp | Format::Ac4 | Format::Ac4Ims | Format::Aac
            if samplerate != 48000 =>
        {
            Some("48000")
        }
        Format::Thd if samplerate != 48000 && samplerate != 96000 => {
            Some(if samplerate < 72000 { "48000" } else { "96000" })
        }
        _ => None,
    }
}

/// What makes the intermediate wav of two runs of the same input differ,
/// as a part of its name (empty for the plain conversion): the sample rate
/// target of TrueHD (96 kHz stays), the TrueHD downmix, and a silent LFE that
/// is written into a 5.1 / 7.1 wav. Bit depth, channel swap and the rate of
/// the other formats follow from the input.
pub fn intermediate_variant(
    format: Format,
    samplerate: i64,
    channels: i64,
    silent_lfe: impl Into<LfeSlot>,
    downmix: Option<i64>,
) -> String {
    let slot = silent_lfe.into();
    let silent_lfe = slot == LfeSlot::Silent;
    let mut parts = Vec::new();
    if resample_rate(format, samplerate) != resample_rate(Format::Ddp, samplerate) {
        parts.push("thd".to_string());
    }
    let downmix = downmix.filter(|_| ffmpeg_downmixes(format));
    if let Some(d) = downmix {
        parts.push(format!("dm{d}"));
    }
    if silent_lfe && [6, 8].contains(&channels) && downmix != Some(2) {
        parts.push("dl".to_string());
    }
    if slot == LfeSlot::Dropped && channels == 5 {
        parts.push("5ch".to_string());
    }
    if slot == LfeSlot::Dropped && [7, 8].contains(&channels) {
        parts.push("7ch".to_string());
    }
    parts.join(".")
}

pub fn audio_plan(
    format: Format,
    samplerate: i64,
    channels: i64,
    bit_depth: u32,
    track_index: impl Into<TrackIndex>,
    silent_lfe: impl Into<LfeSlot>,
    downmix: Option<i64>,
) -> AudioPlan {
    let slot = silent_lfe.into();
    let track_index = track_index.into();
    let ti = track_index.filter_label();
    // Only TrueHD and AC4 IMS downmix here, the other encoders do it themselves.
    let pan = match downmix.filter(|_| ffmpeg_downmixes(format)) {
        Some(out) => downmix_chain(channels, out, slot == LfeSlot::Silent),
        None => channel_pan(channels, slot),
    };
    let rate = resample_rate(format, samplerate);
    let bit_depth = if rate.is_some() { 32 } else { bit_depth };

    let (resample_args, resample_print) = match rate {
        Some(rate) => {
            let swap = pan.as_ref().map_or(String::new(), |p| format!("{p},"));
            (
                [
                    "-filter_complex",
                    &format!("[{ti}]{swap}aresample=resampler=soxr"),
                    "-ar",
                    rate,
                    "-precision",
                    "28",
                    "-cutoff",
                    "1",
                    "-dither_scale",
                    "0",
                ]
                .map(String::from)
                .to_vec(),
                format!(
                    "-filter_complex [bold color(231)]{}[/bold color(231)] \
-ar [bold color(231)]{rate}[/bold color(231)] \
-precision [bold color(231)]28[/bold color(231)] \
-cutoff [bold color(231)]1[/bold color(231)] \
-dither_scale [bold color(231)]0[/bold color(231)] ",
                    escape(&shell_quote(&format!(
                        "[{ti}]{swap}aresample=resampler=soxr"
                    )))
                ),
            )
        }
        None => (Vec::new(), String::new()),
    };

    let (swap_args, swap_print) = if let (Some(pan), true) = (&pan, resample_args.is_empty()) {
        (
            vec!["-filter_complex".to_string(), format!("[{ti}]{pan}")],
            format!(
                "-filter_complex [bold color(231)]{}[/bold color(231)] ",
                escape(&shell_quote(&format!("[{ti}]{pan}")))
            ),
        )
    } else {
        (Vec::new(), String::new())
    };

    let (map_args, map_print) = if resample_args.is_empty() && swap_args.is_empty() {
        (
            vec!["-map".to_string(), track_index.map_spec()],
            if track_index.stream {
                format!(
                    "-map [bold color(231)]{}[/bold color(231)] ",
                    track_index.map_spec()
                )
            } else {
                format!(
                    "-map [bold color(231)]0:a[/bold color(231)][bold color(231)]:{}[/bold color(231)] ",
                    track_index.n
                )
            },
        )
    } else {
        (Vec::new(), String::new())
    };

    AudioPlan {
        bit_depth,
        map_args,
        map_print,
        swap_args,
        swap_print,
        resample_args,
        resample_print,
        downmix_args: Vec::new(),
        downmix_print: String::new(),
    }
}

pub fn ffmpeg_args(ffmpeg: &str, plan: &AudioPlan, input: &str, wav: &str) -> Vec<String> {
    let mut args: Vec<String> = [ffmpeg, "-y", "-drc_scale", "0"].map(String::from).to_vec();
    args.extend(plan.downmix_args.iter().cloned());
    args.extend(["-i", input].map(String::from));
    args.extend(plan.map_args.iter().cloned());
    args.push("-c".to_string());
    args.push(format!("pcm_s{}le", plan.bit_depth));
    args.extend(plan.swap_args.iter().cloned());
    args.extend(plan.resample_args.iter().cloned());
    args.extend(["-rf64", "always", wav].map(String::from));
    args
}

/// The sample format of the raw PCM that ffmpeg pipes into DEE. DEE reads 16
/// and 24 bit integers and 32 bit floats, no 32 bit integers: 16 and 24 bit
/// plans pipe 24 bit integers (the same data as their wav), the 32 bit plans
/// of the wav route (resampled or 32 bit sources) pipe 32 bit floats.
pub fn pipe_codec(bit_depth: u32) -> &'static str {
    if bit_depth == 32 {
        "pcm_f32le"
    } else {
        "pcm_s24le"
    }
}

/// The raw format name of a pipe codec (`pcm_s24le` is `s24le`).
fn pipe_format(codec: &str) -> &str {
    codec.strip_prefix("pcm_").unwrap_or(codec)
}

/// ffmpeg for a piped job: the same conversion as `ffmpeg_args`, but the
/// result is raw PCM for DEE, written to `output` (see `pipe::ffmpeg_output`:
/// `-`, stdout, on Unix, the named pipe of DEE on Windows).
pub fn ffmpeg_pipe_args(ffmpeg: &str, plan: &AudioPlan, input: &str, output: &str) -> Vec<String> {
    let mut args: Vec<String> = [ffmpeg, "-y", "-drc_scale", "0"].map(String::from).to_vec();
    args.extend(plan.downmix_args.iter().cloned());
    args.extend(["-i", input].map(String::from));
    args.extend(plan.map_args.iter().cloned());
    args.push("-c".to_string());
    args.push(pipe_codec(plan.bit_depth).to_string());
    args.extend(plan.swap_args.iter().cloned());
    args.extend(plan.resample_args.iter().cloned());
    args.extend(["-f", pipe_format(pipe_codec(plan.bit_depth)), output].map(String::from));
    args
}

/// Sample rate of the audio ffmpeg hands to DEE (48 kHz when it resamples).
pub fn pcm_rate(format: Format, samplerate: i64) -> i64 {
    resample_rate(format, samplerate).map_or(samplerate, |rate| rate.parse().unwrap_or(48000))
}

/// The number of samples DEE is told the pipe carries: DEE needs it for a
/// progress percentage. A count below the real one truncates the output, one
/// above it is harmless (the progress stops short), so it is the duration
/// plus one second. `None` for an unknown duration: DEE then reports no
/// progress until it is done.
pub fn pipe_sample_count(duration: f64, rate: i64) -> Option<u64> {
    (duration > 0.0).then(|| ((duration + 1.0) * rate as f64).ceil() as u64)
}

/// The value of DEE's `--input-format` for the raw PCM pipe. `streaming=1`
/// makes DEE keep what it reads in its temp directory for its second step; on
/// Unix it deduces that from the pipe, on Windows a named pipe looks like a
/// file to it and the second step fails without the option.
pub fn pcm_input_format(
    bit_depth: u32,
    rate: i64,
    channels: i64,
    sample_count: Option<u64>,
) -> String {
    let codec = pipe_codec(bit_depth);
    let mut value = format!("{codec}:sample_rate={rate}:channels={channels}:streaming=1");
    if let Some(count) = sample_count {
        value.push_str(&format!(":sample_count={count}"));
    }
    value
}

/// ffmpeg: copies the selected track (of a container or a raw stream) to
/// stdout, as a raw stream of `format` (`truehd`, `dts`) for the stdin of
/// truehdd or harletty. ffmpeg prints timestamp warnings even with
/// `-v error`, only its exit code counts.
pub fn pipe_args(
    ffmpeg: &str,
    input: &str,
    track_index: impl Into<TrackIndex>,
    format: &str,
) -> Vec<String> {
    [
        ffmpeg,
        "-v",
        "error",
        "-nostdin",
        "-i",
        input,
        "-map",
        &track_index.into().map_spec(),
        "-c",
        "copy",
        "-f",
        format,
        "-",
    ]
    .map(String::from)
    .to_vec()
}

/// ffmpeg: decodes the selected track (24-bit FLAC, PCM or TrueHD without
/// Atmos) to a 24-bit wav on stdout, for the stdin of `harletty --codec wav`,
/// which finds Auro-3D in the low bits of the PCM. Nothing may touch the
/// samples (no resampling, no filter, no dither): ffmpeg decodes these codecs
/// bit-exactly to 24 bits. The wav is streamed, its sizes are placeholders.
/// TrueHD is decoded without its dynamic range control.
pub fn wav_pipe_args(
    ffmpeg: &str,
    input: &str,
    track_index: impl Into<TrackIndex>,
    truehd: bool,
) -> Vec<String> {
    let mut args = strings(&[ffmpeg, "-v", "error", "-nostdin"]);
    if truehd {
        args.extend(strings(&["-drc_scale", "0"]));
    }
    args.extend(strings(&[
        "-i",
        input,
        "-map",
        &track_index.into().map_spec(),
    ]));
    args.extend(strings(&["-c:a", "pcm_s24le", "-f", "wav", "-"]));
    args
}

fn ffmpeg_print_with(plan: &AudioPlan, depth: &str, input: &str, output: &str) -> String {
    format!(
        "[bold cyan]ffmpeg[/bold cyan] -y -drc_scale [bold color(231)]0[/bold color(231)] \
{}-i [bold green]{input}[/bold green] \
{}-c [bold color(231)]{}[/bold color(231)] \
{}{}-rf64 [bold color(231)]always[/bold color(231)] \
[bold magenta]{output}[/bold magenta]",
        plan.downmix_print, plan.map_print, depth, plan.swap_print, plan.resample_print
    )
}

/// `ffmpeg_print_with` for a piped job: raw PCM to the pipe.
fn ffmpeg_pipe_print_with(plan: &AudioPlan, input: &str, output: &str) -> String {
    let codec = pipe_codec(plan.bit_depth);
    format!(
        "[bold cyan]ffmpeg[/bold cyan] -y -drc_scale [bold color(231)]0[/bold color(231)] \
{}-i [bold green]{input}[/bold green] \
{}-c [bold color(231)]{codec}[/bold color(231)] \
{}{}-f [bold color(231)]{}[/bold color(231)] {}",
        plan.downmix_print,
        plan.map_print,
        plan.swap_print,
        plan.resample_print,
        pipe_format(codec),
        escape(&shell_quote(output))
    )
}

/// The piped ffmpeg command as printed with `-la` (markup).
pub fn ffmpeg_pipe_print(plan: &AudioPlan, input: &str, output: &str) -> String {
    ffmpeg_pipe_print_with(plan, &escape(&shell_quote(input)), output)
}

/// The piped ffmpeg command as printed by default, with `[input]`.
pub fn ffmpeg_pipe_print_short(plan: &AudioPlan, output: &str) -> String {
    ffmpeg_pipe_print_with(plan, "\\[input]", output)
}

/// The command as printed with `-la` (markup).
pub fn ffmpeg_print(plan: &AudioPlan, input: &str, wav: &str) -> String {
    let depth = format!("pcm_s{}le", plan.bit_depth);
    ffmpeg_print_with(
        plan,
        &depth,
        &escape(&shell_quote(input)),
        &escape(&shell_quote(wav)),
    )
}

/// The codec of the short print: `pcm_s24le`, or for mixed bit depths the
/// distinct ones sorted, e.g. `pcm_s16le/pcm_s24le`.
fn short_codec(depths: &[u32]) -> String {
    let mut distinct = depths.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    let codecs: Vec<String> = distinct.iter().map(|d| format!("pcm_s{d}le")).collect();
    codecs.join("/")
}

/// The command as printed by default, with `[input]` and `[output]`.
/// `plans` are the plans of all inputs (not empty).
pub fn ffmpeg_print_short(plans: &[AudioPlan]) -> String {
    let depths: Vec<u32> = plans.iter().map(|p| p.bit_depth).collect();
    ffmpeg_print_with(&plans[0], &short_codec(&depths), "\\[input]", "\\[output]")
}

pub const INTERMEDIATE_EXISTS_PRINT: &str = "[green]Intermediate already exists[/green]";

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// Everything the command line of an encoder depends on.
#[derive(Debug, Clone)]
pub struct EncodeParams<'a> {
    pub format: Format,
    /// Path of the encoder.
    pub tool: &'a str,
    /// The wav, or the `.atmos` file of the Atmos formats.
    pub input: &'a str,
    /// Value of `--input-format` (`wav`, or the raw PCM of a piped job, see
    /// `pcm_input_format`).
    pub input_format: &'a str,
    pub output: &'a str,
    pub bitrate: u32,
    pub drc: &'a str,
    pub outchannels: i64,
    /// Value of `-c`, see `plan::Layout`.
    pub layout_arg: Option<&'a str>,
    /// Loudness manifest with the custom dialnorm.
    pub input_manifest: Option<&'a str>,
    /// Custom dialnorm given to DEE with `--loudness-management
    /// skip:dialnorm=N`, for every format but AC4.
    pub skip_dialnorm: Option<i64>,
    /// Manifest the AC4 encoders write.
    pub output_manifest: &'a str,
    /// `--start` / `--add-silence` (see `util::delay_options`).
    pub delay: &'a [String],
    pub temp: &'a str,
    /// dee_shim: required for DDP and TrueHD Atmos, and for TrueHD without DRC.
    pub shim: Option<&'a Shim>,
    /// 7.1 DDP in the Blu-ray profile (native), else the standard profile.
    pub bluray: bool,
    /// The profile of DDP Atmos.
    pub atmos_mode: DdpAtmosMode,
    /// The output has no LFE channel (`lfe_on=0`, or a 7.0 layout of dee_shim).
    pub lfe_removed: bool,
    /// DD/DDP of a 5.0 source, encoded by dee_shim's 5.0 layout (needs `shim`;
    /// `--unpadded` for 5 channels, a wav or the raw PCM of a pipe).
    pub five_zero: bool,
    /// DD/DDP: turn off DEE's 90 degree phase shift of the surround channels
    /// (`-e` option); DDP Atmos: dee_shim's `--phase90 off`.
    pub no_phase_shift: bool,
    /// DD/DDP: turn off DEE's LFE low-pass filter (`lfe_filter=0`); only
    /// used when the output has an LFE channel.
    pub no_lfe_filter: bool,
    /// DD/DDP/TrueHD: turn on DEE's 3 dB attenuation of the surround channels
    /// (`surround_3dB_attenuation=1`); only used with surround channels.
    pub surround_3db: bool,
    /// AC4 IMS in music mode (`mode=music`, no dialogue intelligence).
    pub ims_music: bool,
    /// TrueHD at 96 kHz: dee_shim's `--apodise off`, DEE's own encoder
    /// filters every sample of 96 kHz input (not lossless).
    pub apodise_off: bool,
}

/// The `-e` option that turns the phase shift off (the default is on).
const NO_PHASE_SHIFT: &str = ":surround_90deg_phase_shift=0";
/// The `-e` option that turns the LFE low-pass filter off (the default is on).
const NO_LFE_FILTER: &str = ":lfe_filter=0";
/// The `-e` option that turns the surround 3 dB attenuation on (the default is off).
const SURROUND_3DB: &str = ":surround_3dB_attenuation=1";

/// The non-default sub-options of `-e` for DD and DDP: phase shift, LFE
/// low-pass filter (only with an LFE channel), surround 3 dB attenuation
/// (only with surround channels).
fn ddp_options(p: &EncodeParams) -> String {
    let surround = p.outchannels >= 6;
    let mut out = String::new();
    if p.no_phase_shift {
        out.push_str(NO_PHASE_SHIFT);
    }
    if p.no_lfe_filter && surround && !p.lfe_removed {
        out.push_str(NO_LFE_FILTER);
    }
    if p.surround_3db && surround {
        out.push_str(SURROUND_3DB);
    }
    out
}

fn thd_presentation(outchannels: i64) -> &'static str {
    match outchannels {
        2 => "2ch",
        6 => "6ch",
        _ => "8ch",
    }
}

/// The `-e` argument of `dee_ddp_encoder`.
fn ddp_encoder(p: &EncodeParams) -> String {
    let (format, outchannels, drc, lfe_removed) = (p.format, p.outchannels, p.drc, p.lfe_removed);
    let mode = match (format, outchannels) {
        (Format::Dd, _) => "dd",
        (_, 8) => "bluray",
        _ => "ddp",
    };
    // `lfe_on=0` makes a real 5.0, 7.0 is a layout of dee_shim
    let lfe = if lfe_removed && outchannels == 6 {
        ":lfe_on=0"
    } else {
        ""
    };
    format!("{mode}:drc_profile={drc}{lfe}{}", ddp_options(p))
}

/// The command that encodes with DEE (the first item is the program).
pub fn encode_args(p: &EncodeParams) -> Vec<String> {
    let bitrate = p.bitrate.to_string();
    let common = ["--progress", "1", "--overwrite", "1"];
    let mut args = Vec::new();
    match p.format {
        Format::DdpAtmos => {
            // dee_shim runs the encoder, the caller made sure it is there.
            let shim = p.shim.expect("DDP Atmos is encoded with dee_shim");
            // streaming: 5.1 E-AC-3 with JOC (DEE's ddpjoc mode); the 7.1
            // layouts use DEE's bluray mode, /eac3 replaces the AC-3 core
            // with an E-AC-3 independent substream (standard).
            let (layout, mode) = match p.atmos_mode {
                DdpAtmosMode::Streaming => ("5.1", "ddpjoc"),
                DdpAtmosMode::Standard => ("7.1/eac3", "bluray"),
                DdpAtmosMode::Bluray => ("7.1", "bluray"),
            };
            args.extend(strings(&[
                &shim.run,
                "ddpjoc_encoder",
                "--binary",
                p.tool,
                "--layout",
                layout,
                "--oamd-as-is",
                "on",
                "--bitrate",
                &bitrate,
            ]));
            // The Atmos render is unchanged, this is the phase shift of the
            // coded backbone (a shim option, not part of DEE's -e).
            if p.no_phase_shift {
                args.extend(strings(&["--phase90", "off"]));
            }
            args.push("--".to_string());
            args.extend(strings(&common));
            args.extend(strings(&["-e", &format!("{mode}:drc_profile={}", p.drc)]));
            args.extend(strings(&["--input-format", "atmos_mezz", "-i", p.input]));
            args.extend(strings(&["-o", p.output]));
        }
        Format::ThdAtmos => {
            // dee_shim runs the encoder, the caller made sure it is there.
            let shim = p.shim.expect("TrueHD Atmos is encoded with dee_shim");
            args.extend(strings(&[
                &shim.run,
                "dthd_encoder",
                "--binary",
                p.tool,
                "--oamd-as-is",
                "on",
                "--as-is",
                "on",
                "--drc",
                p.drc,
                "--",
            ]));
            args.extend(strings(&common));
            args.extend(strings(&[
                "--presentation",
                "atmos:number_of_elements=16:legacy_authoring=0",
                "--input-format",
                "atmos_mezz",
                "-i",
                p.input,
                "-o",
                p.output,
            ]));
        }
        Format::Ac4Atmos => {
            args.push(p.tool.to_string());
            args.extend(strings(&common));
            args.extend(strings(&["-i", p.input, "-o", p.output]));
            args.extend(strings(&["--output-manifest", p.output_manifest]));
            args.extend(strings(&["--level", "3", "--data-rate", &bitrate]));
            args.extend(strings(&["-e", &format!("drc_profile={}", p.drc)]));
        }
        Format::Ac4Ims => {
            // wav (5.1) or the `.atmos` master; no manifest and no temp dir
            args.push(p.tool.to_string());
            args.extend(strings(&common));
            args.extend(strings(&["--input-format", p.input_format, "-i", p.input]));
            args.extend(strings(&["-o", p.output]));
            args.extend(strings(&["--data-rate", &bitrate]));
            // DEE's music mode only takes music_light and no dialogue intelligence
            let (encoder, management) = if p.ims_music {
                (
                    "mode=music:drc_profile=music_light".to_string(),
                    "measure_only:dialogue_intelligence=0",
                )
            } else {
                (format!("drc_profile={}", p.drc), "measure_only")
            };
            args.extend(strings(&["-e", &encoder]));
            args.extend(strings(&["--loudness-management", management]));
        }
        Format::Thd => {
            // The TrueHD encoder has no `none` preset, dee_shim adds it (and
            // its --drc wins over the profile of the presentation). dee_shim
            // also turns off the apodising filter of 96 kHz input.
            let drc_none = p.drc == "none";
            let shim = p.shim.filter(|_| drc_none || p.apodise_off);
            match shim {
                Some(shim) => {
                    args.extend(strings(&[&shim.run, "dthd_encoder", "--binary", p.tool]));
                    if drc_none {
                        args.extend(strings(&["--drc", "none"]));
                    }
                    if p.apodise_off {
                        args.extend(strings(&["--apodise", "off"]));
                    }
                    args.push("--".to_string());
                }
                None => args.push(p.tool.to_string()),
            }
            args.extend(strings(&common));
            args.push("--presentation".to_string());
            // The shim overrides the profile, the encoder itself takes a valid one.
            let drc = if shim.is_some() && drc_none {
                "film_light"
            } else {
                p.drc
            };
            // only the 6ch and 8ch presentations have the attenuation
            let s3a = if p.surround_3db && p.outchannels >= 6 {
                SURROUND_3DB
            } else {
                ""
            };
            args.push(format!(
                "{}:drc_profile={drc}{s3a}",
                thd_presentation(p.outchannels)
            ));
            args.extend(strings(&["--input-format", p.input_format, "-i", p.input]));
            args.extend(strings(&["-o", p.output]));
        }
        Format::Ddp if p.outchannels == 8 && (!p.bluray || p.lfe_removed) => {
            // The standard 7.1 profile (E-AC-3 independent and dependent
            // substreams) is a dee_shim layout, which supplies the -e. So are
            // both 7.0 profiles (7.0 is the Blu-ray AC-3 core). With
            // --unpadded the wav (or raw PCM) holds the channels of the layout in the
            // order of `dee_shim ddp_encoder --list`: 8 for 7.1 (L R C LFE Ls
            // Rs Lrs Rrs), 7 for 7.0 (no LFE slot).
            let shim = p
                .shim
                .expect("standard 7.1 and 7.0 DDP are encoded with dee_shim");
            let layout = match (p.bluray, p.lfe_removed) {
                (false, false) => "7.1/eac3",
                (false, true) => "7.0/eac3",
                (true, _) => "7.0",
            };
            args.extend(strings(&[
                &shim.run,
                "ddp_encoder",
                "--binary",
                p.tool,
                "--layout",
                layout,
            ]));
            // 7.0 (no LFE slot) is read unpadded, a wav or the raw PCM of a
            // pipe; 7.1 fills all 8 slots and only gets it for a wav
            if p.lfe_removed || p.input_format == "wav" {
                args.push("--unpadded".to_string());
            }
            args.extend(strings(&["--bitrate", &bitrate, "--"]));
            args.extend(strings(&common));
            // DRC is DEE's own sub-option; the shim keeps it and sets the
            // mode of the layout (`ddp` for /eac3, `bluray` for 7.0).
            let mode = if layout == "7.0" { "bluray" } else { "ddp" };
            args.extend(strings(&[
                "-e",
                &format!("{mode}:drc_profile={}{}", p.drc, ddp_options(p)),
            ]));
            args.extend(strings(&["--input-format", p.input_format, "-i", p.input]));
            args.extend(strings(&["-o", p.output]));
            match p.skip_dialnorm {
                Some(n) => args.extend(strings(&[
                    "--loudness-management",
                    &format!("skip:dialnorm={n}"),
                ])),
                None => args.extend(strings(&["--loudness-management", "measure_only"])),
            }
            if let Some(manifest) = p.input_manifest {
                args.extend(strings(&["--input-manifest", manifest]));
            }
        }
        Format::Dd | Format::Ddp | Format::Ac4 | Format::Aac => {
            match p.shim.filter(|_| p.five_zero) {
                Some(shim) => {
                    // The mode and DEE's options are the native ones, but the
                    // shim takes the data rate. A wav holds the 5 channels of
                    // the layout (L R C Ls Rs), the pipe carries raw PCM as
                    // it is.
                    args.extend(strings(&[
                        &shim.run,
                        "ddp_encoder",
                        "--binary",
                        p.tool,
                        "--layout",
                        "5.0",
                    ]));
                    if p.format == Format::Dd {
                        args.extend(strings(&["--mode", "dd"]));
                    }
                    args.push("--unpadded".to_string());
                    args.extend(strings(&["--bitrate", &bitrate, "--"]));
                }
                None => args.push(p.tool.to_string()),
            }
            args.extend(strings(&common));
            args.extend(strings(&["--input-format", p.input_format, "-i", p.input]));
            args.extend(strings(&["-o", p.output]));
            match p.format {
                Format::Ac4 => {
                    args.extend(strings(&["--output-manifest", p.output_manifest]));
                    args.extend(strings(&["--data-rate", &bitrate]));
                    args.extend(strings(&["-e", &format!("drc_profile={}", p.drc)]));
                }
                Format::Aac => {
                    args.extend(strings(&["-e", "aaclc", "--data-rate", &bitrate]));
                }
                _ => {
                    args.extend(strings(&["-e", &ddp_encoder(p)]));
                    if !(p.five_zero && p.shim.is_some()) {
                        args.extend(strings(&["--data-rate", &bitrate]));
                    }
                }
            }
            if let Some(layout) = p.layout_arg {
                args.extend(strings(&["-c", layout]));
            }
            let management = match (p.format, p.skip_dialnorm) {
                (Format::Aac, _) => "skip".to_string(),
                (_, Some(n)) => format!("skip:dialnorm={n}"),
                _ => "measure_only".to_string(),
            };
            args.extend(strings(&["--loudness-management", &management]));
            if let Some(manifest) = p.input_manifest {
                args.extend(strings(&["--input-manifest", manifest]));
            }
        }
    }
    if let Some(n) = p.skip_dialnorm
        && matches!(p.format, Format::DdpAtmos | Format::Thd | Format::ThdAtmos)
    {
        args.extend(strings(&[
            "--loudness-management",
            &format!("skip:dialnorm={n}"),
        ]));
    }
    args.extend(p.delay.iter().cloned());
    // The DDP Atmos, AC4 Atmos and AC4 IMS encoders don't know the option.
    if !matches!(
        p.format,
        Format::DdpAtmos | Format::Ac4Atmos | Format::Ac4Ims
    ) {
        args.extend(strings(&["--temp-dir", p.temp]));
    }
    args
}

/// `dee_measure_loudness`: measures the wav and writes the loudness manifest
/// (the tool has no `--temp-dir`).
pub fn measure_args(tool: &str, input_format: &str, wav: &str, manifest: &str) -> Vec<String> {
    strings(&[
        tool,
        "--progress",
        "1",
        "--overwrite",
        "1",
        "--input-format",
        input_format,
        "-i",
        wav,
        "--output-manifest",
        manifest,
    ])
}

/// `-mo` for 8-channel input, which `dee_measure_loudness` rejects:
/// `dee_shim measure_loudness --layout 7.1` opens the layout, the native
/// arguments are those of [`measure_args`]. The 8 channels are in the order
/// of `dee_shim measure_loudness --list` (L R C LFE Ls Rs Lrs Rrs).
pub fn measure_shim_args(
    shim: &str,
    tool: &str,
    input_format: &str,
    wav: &str,
    manifest: &str,
) -> Vec<String> {
    let mut args = strings(&[
        shim,
        "measure_loudness",
        "--binary",
        tool,
        "--layout",
        "7.1",
        "--",
    ]);
    args.extend(
        measure_args(tool, input_format, wav, manifest)
            .into_iter()
            .skip(1),
    );
    args
}

/// `-mo` of a TrueHD Atmos source: `dee_measure_loudness` on the decoded
/// `.atmos` (`--input-format atmos_mezz`). It prints the binaural and the
/// multichannel loudness, exits on its own and writes no file.
pub fn measure_atmos_args(tool: &str, atmos: &str) -> Vec<String> {
    strings(&[
        tool,
        "--progress",
        "1",
        "--overwrite",
        "1",
        "--input-format",
        "atmos_mezz",
        "-i",
        atmos,
    ])
}

/// truehdd: decodes the Atmos presentation to `<output_prefix>.atmos` (and
/// `.atmos.metadata`, `.atmos.audio`). `warp_mode`, `bed_conform` and
/// `fill_gaps` are passed only when set. The log is JSON (`--log-format
/// json`, a global option) and `--progress` makes truehdd log a progress
/// record every second or so, for files and for the stdin alike.
pub fn decode_args(
    truehdd: &str,
    input: &str,
    output_prefix: &str,
    warp_mode: Option<WarpMode>,
    bed_conform: bool,
    fill_gaps: bool,
) -> Vec<String> {
    let mut args = strings(&[
        truehdd,
        "--log-format",
        "json",
        "decode",
        "--presentation",
        "3",
        "--json",
        "--progress",
    ]);
    if let Some(mode) = warp_mode {
        args.push("--warp-mode".to_string());
        args.push(mode.name().to_string());
    }
    if bed_conform {
        args.push("--bed-conform".to_string());
    }
    if fill_gaps {
        args.push("--fill-gaps".to_string());
    }
    args.extend(strings(&["--output-path", output_prefix, input]));
    args
}

/// harletty: prints the DTS:X / Auro-3D facts of a DTS stream as one JSON line.
/// `input` is a raw DTS file, or `-` for the stdin (a track copied by ffmpeg).
/// It stops on its own after at most 20 seconds of audio. With `wav` the input
/// is a PCM wav (`--codec wav`, a pipe from [`wav_pipe_args`]) that can carry
/// Auro-3D in its low bits.
pub fn harletty_info_args(harletty: &str, input: &str, wav: bool) -> Vec<String> {
    let mut args = strings(&[harletty]);
    if wav {
        args.extend(strings(&["--codec", "wav"]));
    }
    args.extend(strings(&["--loglevel", "off", "info", "--json", input]));
    args
}

/// harletty: decodes the DTS:X or Auro-3D presentation of a DTS stream to
/// `<output_prefix>.atmos` (and `.atmos.metadata`, `.atmos.audio`), the same
/// master set truehdd writes. The log is JSON for deew to read. The bed is
/// always conformed (an Atmos bed can't hold the corner heights of DTS:X and
/// Auro-3D, they become static objects). `warp_mode` is passed only when set.
/// `--threads 0` (DTS input only) decodes on all cores, harletty's default is
/// one thread; the output is identical. No `--no-estimate-progress`: DTS has
/// no frame counting pre-pass, and harletty skips it for the stdin anyway.
pub fn harletty_decode_args(
    harletty: &str,
    input: &str,
    output_prefix: &str,
    warp_mode: Option<WarpMode>,
    wav: bool,
) -> Vec<String> {
    let mut args = strings(&[harletty]);
    if wav {
        // a PCM wav from ffmpeg, with Auro-3D in its low bits
        args.extend(strings(&["--codec", "wav"]));
    }
    args.extend(strings(&[
        "--log-format",
        "json",
        "--loglevel",
        "info",
        "decode",
    ]));
    if !wav {
        args.extend(strings(&["--codec", "dts", "--threads", "0"]));
    }
    args.push("--bed-conform".to_string());
    if let Some(mode) = warp_mode {
        args.push("--warp-mode".to_string());
        args.push(mode.name().to_string());
    }
    args.extend(strings(&["--output-path", output_prefix, input]));
    args
}

/// How a path argument is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Input,
    Output,
    Manifest,
}

fn shown(option: &str) -> Option<Shown> {
    match option {
        "-i" => Some(Shown::Input),
        "-o" | "--output-path" => Some(Shown::Output),
        "--input-manifest" | "--output-manifest" => Some(Shown::Manifest),
        _ => None,
    }
}

/// The command as printed (markup). With `short` the files are shown as
/// `[input]`, `[output]` and `[manifest]` so one line describes every input.
pub fn print_command(args: &[String], short: bool) -> String {
    let program = crate::util::file_name(&args[0]);
    let mut out = format!("[bold cyan]{}[/bold cyan]", escape(&shell_quote(program)));
    // truehdd and harletty take the input as their last argument.
    let positional_input = program.starts_with("truehdd") || program.starts_with("harletty");
    // ffmpeg takes the output as its last argument.
    let positional_output = program.starts_with("ffmpeg");
    let mut previous = "";
    for (i, arg) in args.iter().enumerate().skip(1) {
        out.push(' ');
        let kind = if crate::pipe::is_pipe_path(arg) {
            // the pipe from ffmpeg is shown as it is, also in the short form
            None
        } else if positional_input && i == args.len() - 1 && arg != "-" {
            Some(Shown::Input)
        } else if positional_output && i == args.len() - 1 && arg != "-" {
            Some(Shown::Output)
        } else {
            shown(previous)
        };
        let text = match (kind, short) {
            (Some(Shown::Input), true) => "\\[input]".to_string(),
            (Some(Shown::Output), true) => "\\[output]".to_string(),
            (Some(Shown::Manifest), true) => "\\[manifest]".to_string(),
            _ => escape(&shell_quote(arg)),
        };
        match kind {
            Some(Shown::Input) => out.push_str(&format!("[bold green]{text}[/bold green]")),
            Some(_) => out.push_str(&format!("[bold magenta]{text}[/bold magenta]")),
            None if arg.starts_with('-') => out.push_str(&text),
            None => out.push_str(&format!("[bold color(231)]{text}[/bold color(231)]")),
        }
        previous = arg;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn pan_filters_for_the_dee_slot_order() {
        // 5.0 gets a silent LFE in slot 4
        assert_eq!(
            channel_pan(5, false).unwrap(),
            "pan=5.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c3|c5=c4"
        );
        // 7.0 (FL FR FC BL BR SL SR): side pair first, back pair last
        assert_eq!(
            channel_pan(7, false).unwrap(),
            "pan=7.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c5|c5=c6|c6=c3|c7=c4"
        );
        // 7.1 as before, or with the LFE emptied
        assert_eq!(
            channel_pan(8, false).unwrap(),
            "pan=7.1|c0=c0|c1=c1|c2=c2|c3=c3|c4=c6|c5=c7|c6=c4|c7=c5"
        );
        assert_eq!(
            channel_pan(8, true).unwrap(),
            "pan=7.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c6|c5=c7|c6=c4|c7=c5"
        );
        // the 7.0 layouts of dee_shim read 7 channels, L R C Ls Rs Lrs Rrs
        assert_eq!(
            channel_pan(7, LfeSlot::Dropped).unwrap(),
            "pan=7.0|c0=c0|c1=c1|c2=c2|c3=c5|c4=c6|c5=c3|c6=c4"
        );
        assert_eq!(
            channel_pan(8, LfeSlot::Dropped).unwrap(),
            "pan=7.0|c0=c0|c1=c1|c2=c2|c3=c6|c4=c7|c5=c4|c6=c5"
        );
        // and the 5.0 layout 5 channels, L R C Ls Rs
        assert_eq!(
            channel_pan(5, LfeSlot::Dropped).unwrap(),
            "pan=5.0|c0=c0|c1=c1|c2=c2|c3=c3|c4=c4"
        );
        let plan = audio_plan(Format::Ddp, 48000, 7, 24, 0, LfeSlot::Dropped, None);
        assert_eq!(
            plan.swap_args[1],
            "[a:0]pan=7.0|c0=c0|c1=c1|c2=c2|c3=c5|c4=c6|c5=c3|c6=c4"
        );
        // 5.1 needs no filter unless the LFE is emptied
        assert_eq!(channel_pan(6, false), None);
        assert_eq!(
            channel_pan(6, true).unwrap(),
            "pan=5.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c4|c5=c5"
        );
        assert_eq!(channel_pan(2, true), None);
        assert_eq!(channel_pan(1, false), None);
        // the plan: the filter replaces the map, and goes in front of the resampler
        let plan = audio_plan(Format::Ddp, 48000, 5, 24, 0, false, None);
        assert!(plan.map_args.is_empty());
        assert_eq!(
            ffmpeg_args("ffmpeg", &plan, "in.mka", "w.wav")[6..],
            v(&[
                "-c",
                "pcm_s24le",
                "-filter_complex",
                "[a:0]pan=5.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c3|c5=c4",
                "-rf64",
                "always",
                "w.wav"
            ])
        );
        let plan = audio_plan(Format::Ddp, 44100, 7, 24, 1, false, None);
        assert_eq!(plan.bit_depth, 32);
        assert!(plan.resample_args[1].starts_with(
            "[a:1]pan=7.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c5|c5=c6|c6=c3|c7=c4,aresample="
        ));
        let plan = audio_plan(Format::Thd, 48000, 6, 24, 0, true, None);
        assert!(plan.map_args.is_empty());
        assert!(plan.swap_args[1].starts_with("[a:0]pan=5.1|"));
    }
}
