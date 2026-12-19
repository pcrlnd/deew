//! End-to-end tests of the encoding pipeline with fake DEE tools, truehdd and
//! dee_shim (shell scripts) and real ffmpeg/ffprobe (the tests are skipped
//! when those are not installed).

#![cfg(target_os = "linux")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_deew");

/// Spawn, retrying while the freshly written binary is still held open by a
/// concurrently forked child (ETXTBSY).
fn spawn_retry(command: &mut Command) -> std::process::Child {
    for _ in 0..50 {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(10))
            }
            result => return result.unwrap(),
        }
    }
    command.spawn().unwrap()
}

/// Hard link the binary (same filesystem as the temp dirs), else copy it via
/// a temporary name and rename it into place.
fn install_bin(dest: &Path) {
    if std::fs::hard_link(BIN, dest).is_err() {
        let tmp = dest.with_extension("tmp");
        std::fs::copy(BIN, &tmp).unwrap();
        std::fs::rename(&tmp, dest).unwrap();
    }
}

/// The fake DEE tools. The script behaves like the tool it is named after:
/// it writes its arguments to `<tool>.args` next to itself, prints lines in
/// the style of DEE 6.7 and writes the files the real tool would write.
/// Environment variables: `FAKE_FAIL_TOOL` (name of a tool that fails with
/// `FAKE_ERROR`; with `FAKE_STDOUT_FAIL` it prints plain lines to stdout instead), `FAKE_NO_OUTPUT`, `FAKE_WARN`, `FAKE_SLOW` (inputs with `slow` in
/// their name write a partial output and hang).
const FAKE_DEE: &str = r#"#!/bin/sh
dir=$(dirname "$0")
tool=$(basename "$0")
if [ "$1" = "--help" ]; then
  echo "Fake tool."
  echo "This tool belongs to the Dolby Encoding Engine version 6.7.0+fake"
  exit 0
fi
{ echo "--- $tool"; for a in "$@"; do printf '%s\n' "$a"; done; } >> "$dir/$tool.args"
input=""; informat=""; output=""; tempdir=""; omanifest=""; imanifest=""
while [ $# -gt 0 ]; do
  case "$1" in
    -i) input="$2"; shift ;;
    --input-format) informat="$2"; shift ;;
    -o) output="$2"; shift ;;
    --temp-dir) tempdir="$2"; shift ;;
    --output-manifest) omanifest="$2"; shift ;;
    --input-manifest) imanifest="$2"; shift ;;
  esac
  shift
done
if [ -n "$FAKE_STDOUT_FAIL" ] && [ "$FAKE_FAIL_TOOL" = "$tool" ]; then
  echo "Unknown filter (encode_to_dthd)."
  echo "Could not build workflow."
  exit 1
fi
fail() {
  echo "[2026-11-01 22:11:54.300] ERROR: $1"
  echo
  echo "---- Summary of errors and warnings ----"
  echo "ERROR: $1"
  echo "----------------------------------------"
  echo "Exit code: 1"
  exit 1
}
if [ "$input" = /dev/stdin ]; then
  # the piped audio: count what ffmpeg sends, a failing ffmpeg sends nothing
  bytes=$(wc -c)
  echo "$bytes" > "$dir/$tool.stdin"
  if [ "$bytes" -eq 0 ]; then fail "The input is too short."; fi
elif [ "$input" = /dev/stdin ]; then
  # a failing tool does not read its input, ffmpeg then finds the pipe closed
  if [ "$FAKE_FAIL_TOOL" = "$tool" ]; then fail "$FAKE_ERROR"; fi
  # the piped audio: count what ffmpeg sends, a failing ffmpeg sends nothing
  # (`FAKE_NO_READ`: leave it to the pipe)
  if [ -z "$FAKE_NO_READ" ]; then
    bytes=$(wc -c)
    echo "$bytes" > "$dir/$tool.stdin"
    if [ "$bytes" -eq 0 ]; then fail "The input is too short."; fi
  fi
elif [ ! -f "$input" ]; then fail "File \"$input\" does not exist."; fi
if [ "$FAKE_FAIL_TOOL" = "$tool" ]; then fail "$FAKE_ERROR"; fi
if [ -n "$FAKE_WARN" ]; then
  echo "[2026-11-01 22:11:54.300] WARNING: $FAKE_WARN"
  echo "[2026-11-01 22:11:54.300] WARNING: $FAKE_WARN"
fi
if [ "$tool" = dee_measure_loudness ] && [ "$informat" = atmos_mezz ]; then
  # an Atmos master: the binaural block first, then the multichannel one
  echo "[2026-11-01 22:03:14.420] Step 1/1 : Loudness Measurement"
  printf '[>          ] 0 %%\r[==========>] 100 %%\r\n'
  for kind in binaural multichannel; do
    loud=-30.0; itu=-21.9; range=9.8; peak=-8.9
    if [ "$kind" = multichannel ]; then loud=${FAKE_LOUDNESS:--23.4}; itu=-24.3; range=5.6; peak=-15.3; fi
    echo "[2026-11-01 22:03:14.570] Atmos loudness type: $kind"
    echo "[2026-11-01 22:03:14.570] [Source loudness] measured_loudness=$loud"
    echo "[2026-11-01 22:03:14.570] [Source loudness] gating=dialogue"
    echo "[2026-11-01 22:03:14.570] [Source loudness] speech_percentage=16.1"
    echo "[2026-11-01 22:03:14.570] [Source loudness] dialogue_loudness=$loud"
    echo "[2026-11-01 22:03:14.570] [Source loudness] itu_loudness=$itu"
    echo "[2026-11-01 22:03:14.570] [Source loudness] loudness_range=$range"
    echo "[2026-11-01 22:03:14.570] [Source loudness] sample_peak=-15.4"
    echo "[2026-11-01 22:03:14.570] [Source loudness] true_peak=$peak"
  done
  echo "Exit code: 0"
  exit 0
fi
if [ "$tool" = dee_measure_loudness ]; then
  echo "[2026-11-01 22:03:14.420] Step 1/1 : Loudness Measurement"
  printf '[>          ] 0 %%\r[=====>     ] 50 %%\r[==========>] 100 %%\r\n'
  echo "[2026-11-01 22:03:14.570] [Source loudness] measured_loudness=${FAKE_LOUDNESS:--23.4}"
  echo "[2026-11-01 22:03:14.570] [Source loudness] gating=level"
  echo "[2026-11-01 22:03:14.570] [Source loudness] speech_percentage=measurement_disabled"
  cat > "$omanifest" <<'EOF'
{
  "loudness_manifest": {
    "version": "2.0.0",
    "tracks": [
      {
        "id": "x",
        "source_sample_rate": 48000,
        "channel_based_loudness": {
          "multichannel_5_1": {
            "integrated_loudness": -23.4,
            "integrated_speech_gated_loudness": -23.4,
            "true_peaks": [-1.0]
          }
        }
      }
    ]
  }
}
EOF
  exit 0
fi
if [ -n "$imanifest" ]; then
  dn=$(sed -n 's/.*"integrated_loudness": *\(-[0-9.]*\).*/\1/p' "$imanifest" | head -1)
  echo "[2026-11-01 22:01:24.690] [Source loudness] measured_loudness=$dn"
  echo "[2026-11-01 22:01:24.690] Step 1/1 : Encoding"
  printf '[>          ] 0 %%\r[=====>     ] 50 %%\r[==========>] 100 %%\r\n'
elif [ "$tool" = dee_aac_encoder ] || [ "$tool" = dee_dthd_encoder ]; then
  echo "[2026-11-01 22:01:24.690] Step 1/1 : Encoding"
  printf '[>          ] 0 %%\r[=====>     ] 50 %%\r[==========>] 100 %%\r\n'
else
  echo "[2026-11-01 22:01:24.690] Step 1/2 : Loudness Measurement"
  printf '[>          ] 0 %%\r[=====>     ] 12 %%\r[==========>] 50 %%\r\n'
  echo "[2026-11-01 22:01:24.838] [Source loudness] measured_loudness=${FAKE_LOUDNESS:--23.4}"
  echo "[2026-11-01 22:01:24.838] [Source loudness] gating=dialogue"
  echo "[2026-11-01 22:01:24.838] [Source loudness] speech_percentage=16.1"
  echo "[2026-11-01 22:01:24.900] Step 2/2 : Encoding"
  printf '[==========>] 50 %%\r[=======>    ] 75 %%\r[==========>] 100 %%\r\n'
fi
if [ -n "$omanifest" ]; then echo '{}' > "$omanifest"; fi
if [ "$tool" = dee_dthd_encoder ]; then echo log > "$output.log.html"; echo mll > "$output.mll"; fi
if [ -n "$tempdir" ]; then echo x > "$tempdir/dee-internal"; fi
if [ -n "$FAKE_SLOW" ]; then
  case "$input" in
    *slow*|/dev/stdin) printf partial > "$output"; sleep 30 ;;
  esac
fi
if [ -z "$FAKE_NO_OUTPUT" ]; then printf 'fake %s' "$tool" > "$output"; fi
echo "Exit code: 0"
"#;

/// A fake truehdd 0.8.0: `--version`, and `decode` logs JSON on its stderr and
/// writes the three `.atmos` files. `FAKE_SHORT` makes it report far less
/// audio than the input has, `FAKE_NO_ATMOS` leaves the Atmos presentation
/// out of the result, `FAKE_FAIL_TOOL=truehdd` makes it fail with an ERROR
/// record, `FAKE_PROGRESS` logs a progress record half way and waits,
/// `FAKE_SPLIT` writes a stream that is 5.1 for the first second and Atmos
/// then, `FAKE_WARN_RULE` logs 120 identical conformance warnings and
/// `FAKE_WARN_BED` a bed conform warning, `FAKE_FILLED=N` reports N filled
/// samples (`filledSamples`, 0 by default).
const FAKE_TRUEHDD: &str = r#"#!/bin/sh
dir=$(dirname "$0")
if [ "$1" = "--version" ]; then
  echo "truehdd 0.8.0 (truehd library 0.9.0) Built: fake"
  exit 0
fi
{ echo "---"; for a in "$@"; do printf '%s\n' "$a"; done; } >> "$dir/truehdd.args"
prefix=""; last=""
while [ $# -gt 0 ]; do
  case "$1" in --output-path) prefix="$2"; shift ;; esac
  last="$1"
  shift
done
# the input is stdin: take everything ffmpeg sends
total=100
if [ "$last" = "-" ]; then bytes=$(wc -c); echo "$bytes" > "$dir/truehdd.stdin"; total=null; fi
echo '{"ts":"t","lvl":"INFO","msg":"0.8.0 (truehd library 0.9.0) Built: fake"}' >&2
if [ "$FAKE_FAIL_TOOL" = truehdd ]; then
  echo '{"ts":"t","lvl":"ERROR","msg":"bad stream","code":"error.parse"}' >&2
  exit 4
fi
if [ -n "$FAKE_PROGRESS" ]; then
  echo '{"ts":"t","lvl":"INFO","msg":"Decoded 50 frames (00:00:01.000)","event":"progress","frames":50,"samples":48000,"sampleRate":48000,"time":1,"totalFrames":'$total'}' >&2
  sleep 1
fi
if [ -n "$FAKE_WARN_RULE" ]; then
  i=0
  while [ $i -lt 120 ]; do
    echo '{"ts":"t","lvl":"WARN","msg":"hires output timing is invalid","code":"restart_header.invalid_hires_output_timing"}' >&2
    i=$((i+1))
  done
fi
if [ -n "$FAKE_WARN_BED" ]; then
  echo '{"ts":"t","lvl":"WARN","msg":"Atmos metadata arrived after the probe range","code":"bed_conform.metadata_after_probe"}' >&2
fi
echo '{"ts":"t","lvl":"INFO","msg":"Decoded 100 frames (00:00:02.000)","event":"progress","frames":100,"samples":96000,"sampleRate":48000,"time":2,"totalFrames":'$total'}' >&2
samples=96000
if [ -n "$FAKE_SHORT" ]; then samples=8600; fi
head='{"version":"0.8.0","input":"x","frames":100,"skippedFrames":0,"concealedFrames":0,"branches":0,"invalidBranches":0,"samples":'$samples',"filledSamples":'${FAKE_FILLED:-0}',"sampleRate":48000,'
atmos='"files":["'$prefix'.atmos","'$prefix'.atmos.metadata","'$prefix'.atmos.audio"]'
if [ -n "$FAKE_NO_ATMOS" ]; then
  printf pcm > "$prefix.caf"
  echo "$head"'"presentations":[{"index":1,"format":"caf","channels":6,"files":["'$prefix'.caf"],"segments":[{"startFrame":0,"startTime":0,"frames":100,"samples":'$samples',"sampleRate":48000,"format":"caf","channels":6,"bedChannels":null,"objects":null,"files":["'$prefix'.caf"]}]}]}'
elif [ -n "$FAKE_SPLIT" ]; then
  printf pcm > "$prefix.caf"
  printf damf > "${prefix}_1200.atmos"
  printf meta > "${prefix}_1200.atmos.metadata"
  printf audio > "${prefix}_1200.atmos.audio"
  split='"files":["'$prefix'_1200.atmos","'$prefix'_1200.atmos.metadata","'$prefix'_1200.atmos.audio"]'
  echo "$head"'"presentations":[{"index":1,"format":"caf","channels":6,"files":["'$prefix'.caf"],"segments":[{"startFrame":0,"startTime":0,"frames":1200,"samples":48000,"sampleRate":48000,"format":"caf","channels":6,"bedChannels":null,"objects":null,"files":["'$prefix'.caf"]}]},{"index":3,"format":"damf","channels":25,'"$split"',"segments":[{"startFrame":1200,"startTime":1.0000000000003,"frames":1200,"samples":48000,"sampleRate":48000,"format":"damf","channels":25,"bedChannels":10,"objects":15,'"$split"'}]}]}'
else
  printf damf > "$prefix.atmos"
  printf meta > "$prefix.atmos.metadata"
  printf audio > "$prefix.atmos.audio"
  echo "$head"'"presentations":[{"index":3,"format":"damf","channels":12,'"$atmos"',"segments":[{"startFrame":0,"startTime":0,"frames":100,"samples":'$samples',"sampleRate":48000,"format":"damf","channels":12,"bedChannels":1,"objects":11,'"$atmos"'}]}]}'
fi
"#;

/// A fake harletty: `taxonomy` prints the version (`FAKE_HARLETTY_VERSION`),
/// `info` reports what `FAKE_SPATIAL` says (`dtsx` by default, `plain` for a
/// `--codec wav` input, `auro`,
/// `plain`, `nocodec`, or `error`, which fails), and `decode` writes the
/// three `.atmos` files, the audio a CAF of `FAKE_SAMPLES` stereo frames at
/// 48 kHz (96000 by default). `FAKE_WARN` adds a WARN record to the log,
/// `FAKE_FAIL_TOOL=harletty` makes `decode` fail.
const FAKE_HARLETTY: &str = r#"#!/bin/sh
dir=$(dirname "$0")
cmd=""
skip=""
for a in "$@"; do
  if [ -n "$skip" ]; then skip=""; continue; fi
  case "$a" in
    --loglevel|--log-format|--codec) skip=1 ;;
    taxonomy|info|decode) cmd="$a"; break ;;
  esac
done
log() { { echo "---"; for a in "$@"; do printf '%s\n' "$a"; done; } >> "$dir/harletty.$cmd.args"; }
wav=""; prev=""; codec="DTS-HD MA"
for a in "$@"; do if [ "$prev" = "--codec" ] && [ "$a" = wav ]; then wav=1; fi; prev="$a"; done
if [ -n "$wav" ]; then codec=PCM; fi
if [ "$cmd" = taxonomy ]; then
  echo '{"schema":1,"harletty":"'"${FAKE_HARLETTY_VERSION:-0.10.0}"'","build":"fake","taxonomy":4}'
  exit 0
fi
log "$@"
# a harletty that can't read PCM: a clap usage error
if [ -n "$wav" ] && [ -n "$FAKE_REJECT_WAV" ]; then
  echo "error: invalid value 'wav' for '--codec <CODEC>'" >&2
  exit 2
fi
prefix=""; last=""
while [ $# -gt 0 ]; do
  case "$1" in --output-path) prefix="$2"; shift ;; esac
  last="$1"
  shift
done
if [ "$cmd" = info ]; then
  # harletty stops reading early, ffmpeg gets a broken pipe
  if [ "$last" = "-" ]; then head -c 1000 > /dev/null; fi
  head='{"schema":1,"harletty":"0.10.0","build":"fake","taxonomy":4,'
  # plain PCM has no Auro-3D unless a test says so
  spatial="${FAKE_SPATIAL:-dtsx}"
  if [ -z "$FAKE_SPATIAL" ] && [ -n "$wav" ]; then spatial=plain; fi
  case "$spatial" in
    dtsx) echo "$head"'"codec":"DTS-HD MA","channels":8,"sample_rate":48000,"spatial":{"label":"DTS:X-7.1.4+3","kind":"dtsx","objects":3,"fixed":4,"experimental":true,"presentation":"ObjectsD0"},"frames_seen":1,"seconds_seen":0.01}' ;;
    auro) echo "$head"'"codec":"'"$codec"'","channels":8,"sample_rate":48000,"spatial":{"label":"Auro-3D-13.1","kind":"auro","objects":null,"fixed":null,"experimental":false},"frames_seen":1,"seconds_seen":0.01}' ;;
    plain) echo "$head"'"codec":"DTS","channels":6,"sample_rate":48000,"spatial":null,"frames_seen":1,"seconds_seen":1.0}' ;;
    nocodec) echo "$head"'"codec":null,"error":"no DTS frame found","channels":null,"sample_rate":null,"spatial":null,"frames_seen":0,"seconds_seen":0.0}' ;;
    error) echo "Error: Failed to open input: boom" >&2; exit 1 ;;
  esac
  exit 0
fi
# decode: the input is stdin, take everything ffmpeg sends
if [ "$last" = "-" ]; then bytes=$(wc -c); echo "$bytes" > "$dir/harletty.stdin"; fi
echo '{"ts":2026-11-13T16:55:49Z,"lvl":"INFO","msg":"Decoding DTS stream: x (strict mode: false)"}' >&2
if [ -n "$FAKE_WARN" ]; then
  echo '{"ts":2026-11-13T16:55:49Z,"lvl":"WARN","msg":"DTS core decode error (dropping frame): Err(x)"}' >&2
  echo '{"ts":2026-11-13T16:55:49Z,"lvl":"WARN","msg":"DTS:X ObjectsD0 is an experimental presentation: its feed identities rest on corpus evidence"}' >&2
fi
if [ "$FAKE_FAIL_TOOL" = harletty ]; then
  echo '{"ts":2026-11-13T16:55:49Z,"lvl":"ERROR","msg":"bad stream"}' >&2
  echo "Error: bad stream" >&2
  exit 1
fi
printf damf > "$prefix.atmos"
printf meta > "$prefix.atmos.metadata"
{
  printf 'caff\000\001\000\000'
  printf 'desc\000\000\000\000\000\000\000\040\100\347\160\000\000\000\000\000lpcm\000\000\000\004\000\000\000\006\000\000\000\001\000\000\000\002\000\000\000\030'
  printf 'data\377\377\377\377\377\377\377\377\000\000\000\000'
  head -c $(( ${FAKE_SAMPLES:-96000} * 6 )) /dev/zero
} > "$prefix.atmos.audio"
"#;

/// A fake dee_shim: runs the binary after `--` with the arguments after it
/// and glues a line of its own in front of the first line of DEE.
const FAKE_DSHIM: &str = r#"#!/bin/sh
dir=$(dirname "$0")
if [ "$1" = "--version" ]; then
  echo "dee_shim v0.5.0+g790d050"
  exit 0
fi
{ echo "---"; for a in "$@"; do printf '%s\n' "$a"; done; } >> "$dir/dee_shim.args"
binary=""
while [ $# -gt 0 ]; do
  case "$1" in
    --binary) binary="$2"; shift ;;
    --) shift; break ;;
  esac
  shift
done
printf 'dshim ok   fake patch'
exec "$binary" "$@"
"#;

/// ffprobe as deew sees it: the real one, but the TrueHD streams get the
/// Atmos profile (ffmpeg can't encode Atmos). `FAKE_NO_PROFILE` keeps the
/// real output. `FAKE_DTSX` gives the DTS streams the DTS:X profile.
const FAKE_FFPROBE: &str = r#"#!/bin/sh
if [ -n "$FAKE_NO_PROFILE" ]; then exec ffprobe "$@"; fi
# keep the exit code and stderr of ffprobe
tmp=$(mktemp)
ffprobe "$@" > "$tmp" 2> "$tmp.err"
status=$?
cat "$tmp.err" >&2
dtsx=""
if [ -n "$FAKE_DTSX" ]; then dtsx='s/"profile": "DTS",/"profile": "DTS-HD MA + DTS:X",/'; fi
sed -e 's/"codec_name": "truehd",/"codec_name": "truehd", "profile": "Dolby TrueHD + Dolby Atmos",/' ${dtsx:+-e "$dtsx"} "$tmp"
rm -f "$tmp" "$tmp.err"
exit $status
"#;

const DEE_TOOLS: [&str; 8] = [
    "dee_ddp_encoder",
    "dee_ddpjoc_encoder",
    "dee_ac4_encoder",
    "dee_ac4ajoc_encoder",
    "dee_ac4ims_encoder",
    "dee_aac_encoder",
    "dee_dthd_encoder",
    "dee_measure_loudness",
];

fn write_script(path: &Path, content: &str) {
    fs::write(path, content).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A command that does not inherit cargo's `LD_LIBRARY_PATH`, which makes
/// every start of ffmpeg search the (slow) build directories first.
fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command.env_remove("LD_LIBRARY_PATH");
    command
}

fn tool_available(name: &str) -> bool {
    command(name)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// A test environment: fake tools, config, temp and output directories.
struct Env {
    dir: tempfile::TempDir,
}

/// The config text with `lines` added at the start of `[defaults]`.
fn with_defaults(config: &str, lines: &str) -> String {
    assert!(config.contains("[defaults]\n"));
    config.replacen("[defaults]\n", &format!("[defaults]\n{lines}\n"), 1)
}

impl Env {
    /// `None` (and a printed note) if ffmpeg or ffprobe are missing.
    fn new() -> Option<Env> {
        if !tool_available("ffmpeg") || !tool_available("ffprobe") {
            eprintln!("skipping: ffmpeg/ffprobe not found in PATH");
            return None;
        }
        let env = Env {
            dir: tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap(),
        };
        for dir in ["bin/dee", "shim", "empty", "xdg", "work"] {
            fs::create_dir_all(env.path(dir)).unwrap();
        }
        // one script, linked under the names of all the tools
        let first = env.dee().join(DEE_TOOLS[0]);
        write_script(&first, FAKE_DEE);
        for tool in &DEE_TOOLS[1..] {
            let link = env.dee().join(tool);
            if fs::hard_link(&first, &link).is_err() {
                write_script(&link, FAKE_DEE);
            }
        }
        // the tools are next to the private copy of the binary
        write_script(&env.path("bin/truehdd"), FAKE_TRUEHDD);
        write_script(&env.path("bin/harletty"), FAKE_HARLETTY);
        write_script(&env.path("bin/dee_shim"), FAKE_DSHIM);
        write_script(&env.path("bin/ffprobe"), FAKE_FFPROBE);
        // a private copy of the binary: the config lives next to it
        install_bin(&env.bin());
        env.write_config();
        Some(env)
    }

    /// Feed DEE through the pipe (the config of the tests turns it off).
    fn set_pipe(&self, on: bool) {
        let text = fs::read_to_string(self.config()).unwrap();
        let mode = if on { "'always'" } else { "'never'" };
        fs::write(
            self.config(),
            text.replace("pipe = 'never'", &format!("pipe = {mode}"))
                .replace("pipe = 'always'", &format!("pipe = {mode}")),
        )
        .unwrap();
    }

    fn write_config(&self) {
        fs::write(
            self.config(),
            format!(
                "config_version = 2\nlogo = 0\nsummary_sections = ['binaries', 'input_info', 'output_info', 'other']\n\
                 [defaults]\ntemp_path = '{}'\nmax_instances = 2\npipe = 'never'\n\
                 [defaults.bitrates]\ndd_1_0 = 128\ndd_2_0 = 256\ndd_5_1 = 640\n\
                 ddp_1_0 = 128\nddp_2_0 = 256\nddp_5_1 = 1024\nddp_7_1_standard = 1536\nddp_7_1_bluray = 1536\n\
                 ddp_atmos_streaming = 1024\nddp_atmos_standard = 1536\nddp_atmos_bluray = 1536\nac4_2_0 = 256\nac4_5_1 = 448\nac4_atmos = 448\n\
                 aac_2_0 = 256\n",
                self.temp().display()
            ),
        )
        .unwrap();
    }

    /// The private copy of the binary.
    fn bin(&self) -> PathBuf {
        self.path("bin/deew")
    }

    /// The config file next to the private copy of the binary.
    fn config(&self) -> PathBuf {
        self.path("bin/config.toml")
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// The `dee` folder of the fake DEE tools, next to the binary.
    fn dee(&self) -> PathBuf {
        self.path("bin/dee")
    }

    fn temp(&self) -> PathBuf {
        self.path("temp")
    }

    fn out(&self) -> PathBuf {
        self.path("out")
    }

    fn work(&self) -> PathBuf {
        self.path("work")
    }

    /// Generate a 2 s silent file; `layout` is an ffmpeg channel layout.
    fn media(&self, name: &str, layout: &str, rate: u32, codec: &str) -> PathBuf {
        let path = self.work().join(name);
        let status = command("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!(
                "anullsrc=channel_layout={layout}:sample_rate={rate}"
            ))
            .args(["-t", "2", "-c:a", codec])
            .args(["-strict", "-2"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg failed to generate {name}");
        path
    }

    /// A raw TrueHD file, the input of the Atmos formats.
    fn truehd(&self, name: &str) -> PathBuf {
        self.media(name, "7.1", 48000, "truehd")
    }

    /// A Matroska audio file with the raw TrueHD file in it, preceded by an
    /// AC-3 track if `with_ac3`.
    fn mka(&self, name: &str, with_ac3: bool) -> PathBuf {
        let raw = self.truehd("raw.thd");
        let path = self.work().join(name);
        let mut ffmpeg = command("ffmpeg");
        ffmpeg.args(["-v", "error", "-y"]);
        if with_ac3 {
            ffmpeg.args([
                "-f",
                "lavfi",
                "-i",
                "anullsrc=channel_layout=5.1:sample_rate=48000",
            ]);
        }
        ffmpeg.arg("-i").arg(&raw);
        if with_ac3 {
            ffmpeg.args([
                "-t", "2", "-map", "0:a", "-map", "1:a", "-c:0", "ac3", "-c:1", "copy",
            ]);
        } else {
            ffmpeg.args(["-c", "copy"]);
        }
        assert!(ffmpeg.arg(&path).status().unwrap().success());
        path
    }

    fn deew_with(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        spawn_retry(
            command(self.bin())
                .args(args)
                .current_dir(self.work())
                .env("XDG_CONFIG_HOME", self.path("xdg"))
                .env_remove("NO_COLOR")
                .envs(envs.iter().copied())
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        )
        .wait_with_output()
        .unwrap()
    }

    /// Run `deew -np -o <out> <args>`.
    fn deew(&self, args: &[&str]) -> Output {
        self.deew_env(args, &[])
    }

    fn deew_env(&self, args: &[&str], envs: &[(&str, &str)]) -> Output {
        let out = self.out();
        let mut all = vec!["-np", "-o", out.to_str().unwrap()];
        all.extend_from_slice(args);
        self.deew_with(&all, envs)
    }

    /// The arguments of the last run of a fake tool (`None` if it never ran).
    fn last_run(&self, tool: &str) -> Option<Vec<String>> {
        let text = fs::read_to_string(self.dee().join(format!("{tool}.args"))).ok()?;
        let last = text.split("--- ").last()?;
        // the first line is the tool name
        Some(last.lines().skip(1).map(str::to_string).collect())
    }

    fn run(&self, tool: &str) -> Vec<String> {
        self.last_run(tool)
            .unwrap_or_else(|| panic!("{tool} was not run"))
    }

    /// The arguments of truehdd or dee_shim (its file has `---` separators).
    fn run_of(&self, file: &str, dir: &str) -> Option<Vec<String>> {
        let text = fs::read_to_string(self.path(dir).join(file)).ok()?;
        let last = text.split("---\n").last()?;
        Some(last.lines().map(str::to_string).collect())
    }

    fn truehdd_run(&self) -> Option<Vec<String>> {
        self.run_of("truehdd.args", "bin")
    }

    /// The arguments of the last `harletty decode` or `harletty info`.
    fn harletty_run(&self, command: &str) -> Option<Vec<String>> {
        self.run_of(&format!("harletty.{command}.args"), "bin")
    }

    /// A raw DTS file (DTS core, which is what ffmpeg can write).
    fn dts(&self, name: &str) -> PathBuf {
        self.media(name, "5.1", 48000, "dca")
    }

    fn dshim_run(&self) -> Option<Vec<String>> {
        self.run_of("dee_shim.args", "bin")
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn ok(o: &Output) {
    assert_eq!(o.status.code(), Some(0), "{}", stdout(o));
}

/// The value after the option `name`.
fn opt<'a>(args: &'a [String], name: &str) -> &'a str {
    let i = args
        .iter()
        .position(|a| a == name)
        .unwrap_or_else(|| panic!("no {name} in {args:?}"));
    &args[i + 1]
}

fn has(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn ffprobe_field(path: &Path, entry: &str) -> String {
    let out = command("ffprobe")
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries"])
        .arg(format!("stream={entry}"))
        .args(["-of", "default=nw=1:nk=1"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The value of the summary table row `label` (first match).
fn summary_row(text: &str, label: &str) -> String {
    text.lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.trim_matches('│').split('│').map(str::trim).collect();
            (cells.len() == 2 && cells[0] == label).then(|| cells[1].to_string())
        })
        .next()
        .unwrap_or_else(|| panic!("no {label} row in\n{text}"))
}

/// Whether the summary table has a "truehdd" row (not "truehdd version").
fn has_truehdd_row(text: &str) -> bool {
    text.lines()
        .any(|l| l.trim_matches('│').split('│').next().map(str::trim) == Some("truehdd"))
}

/// The value of the last summary table row `label` (the Output section
/// comes after the Input section).
fn last_summary_row(text: &str, label: &str) -> String {
    text.lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.trim_matches('│').split('│').map(str::trim).collect();
            (cells.len() == 2 && cells[0] == label).then(|| cells[1].to_string())
        })
        .next_back()
        .unwrap_or_else(|| panic!("no {label} row in\n{text}"))
}

macro_rules! env_or_skip {
    () => {
        match Env::new() {
            Some(env) => env,
            None => return,
        }
    };
}

fn assert_error(out: &Output, message: &str) {
    assert_eq!(out.status.code(), Some(1), "{}", stdout(out));
    let text = stdout(out);
    // errors of the checks before the run, or the `failed:` line of a job
    assert!(
        text.contains(&format!("ERROR: {message}"))
            || text
                .lines()
                .any(|l| l.starts_with("failed: ") && l.contains(&format!(" - {message}"))),
        "{text}"
    );
    assert!(!text.contains("panicked"), "{text}");
}

/// DEE's per-job directory: `<temp>/dee-<pid>-<job>`.
fn assert_dee_temp(env: &Env, dir: &str) {
    let prefix = format!("{}/dee-", env.temp().display());
    let rest = dir.strip_prefix(&prefix).unwrap_or_else(|| panic!("{dir}"));
    let (pid, job) = rest.split_once('-').unwrap();
    assert!(
        pid.parse::<u32>().is_ok() && job.parse::<usize>().is_ok(),
        "{dir}"
    );
}

fn temp_is_empty(env: &Env) -> bool {
    fs::read_dir(env.temp()).is_ok_and(|mut d| d.next().is_none())
}

#[test]
fn ddp_51_default_and_cleanup() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "in.wav"]);
    ok(&out);
    let text = stdout(&out);
    assert!(text.contains("Running the following commands:"), "{text}");
    assert!(text.contains("1024 kbps"), "{text}");
    assert_eq!(summary_row(&text, "Format"), "DDP");
    assert_eq!(summary_row(&text, "Channels"), "5.1");
    assert_eq!(summary_row(&text, "DEE version"), "6.7.0", "{text}");
    assert_eq!(summary_row(&text, "truehdd version"), "0.8.0");
    assert_eq!(summary_row(&text, "dee_shim version"), "0.5.0+g790d050");
    assert!(!summary_row(&text, "ffmpeg version").is_empty());
    // the output directory is listed in the Output section, cropped to the
    // table's maximum width
    let dir_row = text
        .lines()
        .find(|l| l.contains("│ Directory"))
        .unwrap_or_else(|| panic!("no Directory row: {text}"));
    let shown = dir_row
        .split('│')
        .nth(2)
        .unwrap()
        .trim()
        .trim_end_matches('…');
    assert!(
        shown.len() > 10 && env.out().to_str().unwrap().starts_with(shown),
        "{dir_row}\n{text}"
    );
    // the fake tool wrote the output; the temp files are gone
    assert_eq!(
        fs::read(env.out().join("in.ec3")).unwrap(),
        b"fake dee_ddp_encoder"
    );
    assert!(temp_is_empty(&env));

    let args = env.run("dee_ddp_encoder");
    assert_eq!(args[..4], ["--progress", "1", "--overwrite", "1"]);
    assert_eq!(opt(&args, "--input-format"), "wav");
    assert_eq!(
        opt(&args, "-i"),
        env.temp().join("in.wav").to_str().unwrap()
    );
    assert_eq!(opt(&args, "-o"), env.out().join("in.ec3").to_str().unwrap());
    assert_eq!(opt(&args, "-e"), "ddp:drc_profile=none");
    assert_eq!(opt(&args, "--data-rate"), "1024");
    assert_eq!(opt(&args, "--loudness-management"), "measure_only");
    assert_dee_temp(&env, opt(&args, "--temp-dir"));
    // 5.1 stays 5.1, no dialnorm: no manifest, and the 256 sample shift
    assert!(!has(&args, "-c") && !has(&args, "--input-manifest"));
    assert_eq!(opt(&args, "--start"), "0.005333");
    assert!(env.last_run("dee_measure_loudness").is_none());
    assert!(env.truehdd_run().is_none());
}

#[test]
fn kept_files_with_k() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    ok(&env.deew(&["-i", "in.wav", "-k"]));
    // -k keeps the intermediate wav: 5.1, 24 bit, mapped as is
    let wav = env.temp().join("in.wav");
    assert_eq!(ffprobe_field(&wav, "channels"), "6");
    assert_eq!(ffprobe_field(&wav, "sample_rate"), "48000");
    assert_eq!(ffprobe_field(&wav, "bits_per_sample"), "24");
    assert!(env.out().join("in.ec3").exists());
}

#[test]
fn dd_stereo_rounds_the_bitrate() {
    let env = env_or_skip!();
    env.media("st.wav", "stereo", 48000, "pcm_s16le");
    let out = env.deew(&["-i", "st.wav", "-f", "DD", "-b", "200"]);
    ok(&out);
    assert!(stdout(&out).contains("Consider using qaac or opus for mono and stereo encoding."));
    let args = env.run("dee_ddp_encoder");
    assert_eq!(opt(&args, "--data-rate"), "192");
    assert_eq!(opt(&args, "-e"), "dd:drc_profile=none");
    assert!(env.out().join("st.ac3").exists());
}

#[test]
fn ddp_71_is_standard_through_dee_shim() {
    let env = env_or_skip!();
    env.media("sur.wav", "7.1", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "sur.wav", "-b", "1792"]);
    ok(&out);
    let text = stdout(&out);
    assert_eq!(summary_row(&text, "Profile"), "Standard (dee_shim)");
    assert_eq!(summary_row(&text, "Bitrate"), "1792 kbps");
    let shim = env.dshim_run().unwrap();
    assert_eq!(shim[0], "ddp_encoder");
    assert_eq!(
        opt(&shim, "--binary"),
        env.dee().join("dee_ddp_encoder").to_str().unwrap()
    );
    assert_eq!(opt(&shim, "--layout"), "7.1/eac3");
    assert_eq!(opt(&shim, "--bitrate"), "1792");
    assert!(!has(&shim, "--drc"));
    let args = env.run("dee_ddp_encoder");
    let rest: Vec<String> = shim[shim.iter().position(|a| a == "--").unwrap() + 1..].to_vec();
    assert_eq!(rest, args);
    // the layout supplies the mode and the rate; DRC is DEE's own -e
    assert_eq!(opt(&args, "-e"), "ddp:drc_profile=none");
    assert!(!has(&args, "--data-rate") && !has(&args, "-c"));
    assert_eq!(opt(&args, "--loudness-management"), "measure_only");
    assert_dee_temp(&env, opt(&args, "--temp-dir"));
    assert!(env.out().join("sur.ec3").exists() && !env.out().join("sur.eb3").exists());

    // a rate only the standard profile has, rounded like the others
    ok(&env.deew(&["-i", "sur.wav", "-b", "1100"]));
    assert_eq!(opt(&env.dshim_run().unwrap(), "--bitrate"), "1152");
    // the default is valid for both
    ok(&env.deew(&["-i", "sur.wav"]));
    assert_eq!(opt(&env.dshim_run().unwrap(), "--bitrate"), "1536");
    // -dm 6 is a 5.1 encode, native, 5.1 rates
    ok(&env.deew(&["-i", "sur.wav", "-dm", "6", "-b", "600"]));
    let args = env.run("dee_ddp_encoder");
    assert_eq!(opt(&args, "-e"), "ddp:drc_profile=none");
    assert_eq!(opt(&args, "-c"), "5.1");
    assert_eq!(opt(&args, "--data-rate"), "576");
    assert!(env.out().join("sur.ec3").exists());
}

#[test]
fn seven_one_is_channel_swapped_not_mapped() {
    let env = env_or_skip!();
    env.media("sur.wav", "7.1", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "sur.wav", "-k", "-la"]);
    ok(&out);
    let text = stdout(&out);
    assert!(
        text.contains("pan=7.1|c0=c0|c1=c1|c2=c2|c3=c3|c4=c6|c5=c7|c6=c4|c7=c5"),
        "{text}"
    );
    assert!(!text.contains("-map"), "{text}");
    assert_eq!(ffprobe_field(&env.temp().join("sur.wav"), "channels"), "8");
}

#[test]
fn ac4_5_1_and_stereo() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    ok(&env.deew(&["-i", "in.wav", "-f", "ac4"]));
    let args = env.run("dee_ac4_encoder");
    assert_eq!(opt(&args, "--data-rate"), "448");
    assert_eq!(opt(&args, "-e"), "drc_profile=music_light");
    assert_eq!(opt(&args, "--loudness-management"), "measure_only");
    assert!(!has(&args, "-c"));
    // the 2048 sample delay of the AC-4 encoder is trimmed
    assert_eq!(opt(&args, "--start"), "0.042667");
    assert!(!has(&args, "--add-silence"));
    let manifest = env.temp().join("in.ac4.json");
    assert_eq!(opt(&args, "--output-manifest"), manifest.to_str().unwrap());
    assert!(env.out().join("in.ac4").exists());
    // the manifest of the encoder is a temp file
    assert!(!manifest.exists());
    ok(&env.deew(&["-i", "in.wav", "-f", "ac4", "-k"]));
    assert!(manifest.exists());

    ok(&env.deew(&["-i", "in.wav", "-f", "ac4", "-dm", "2"]));
    let args = env.run("dee_ac4_encoder");
    assert_eq!(opt(&args, "-c"), "stereo");
    assert_eq!(opt(&args, "--data-rate"), "256");
}

#[test]
fn aac_has_no_drc_or_dialnorm_and_trims_the_priming() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "in.wav", "-f", "aac"]);
    ok(&out);
    assert!(
        stdout(&out).contains("Consider using qaac for AAC encoding."),
        "{}",
        stdout(&out)
    );
    let args = env.run("dee_aac_encoder");
    assert_eq!(opt(&args, "-e"), "aaclc");
    assert_eq!(opt(&args, "--data-rate"), "256");
    assert_eq!(opt(&args, "--loudness-management"), "skip");
    // DEE downmixes by itself
    assert!(!has(&args, "-c"));
    // the 1600 sample priming of the AAC encoder (+32 for the downmix) is trimmed
    assert_eq!(opt(&args, "--start"), "0.034");
    assert!(!has(&args, "--add-silence") && !has(&args, "-d"));
    assert!(env.out().join("in.aac").exists());

    // always 2.0: the bitrate table is the stereo one, 5.1 and 7.1 are fine
    ok(&env.deew(&["-i", "in.wav", "-f", "aac", "-dm", "2", "-b", "100"]));
    assert_eq!(opt(&env.run("dee_aac_encoder"), "--data-rate"), "96");
    env.media("sur.wav", "7.1", 48000, "pcm_s24le");
    ok(&env.deew(&["-i", "sur.wav", "-f", "aac"]));
    // no mono: neither as input nor as -dm
    env.media("mono.wav", "mono", 48000, "pcm_s16le");
    let message = "AAC needs a 2.0, 5.1 or 7.1 input (DEE's AAC encoder always outputs 2.0)";
    assert_error(&env.deew(&["-i", "mono.wav", "-f", "aac"]), message);
    assert_error(
        &env.deew(&["-i", "mono.wav", "-f", "aac", "-dm", "1"]),
        message,
    );
    for (file, dm) in [("in.wav", "1"), ("sur.wav", "6"), ("sur.wav", "1")] {
        assert_error(
            &env.deew(&["-i", file, "-f", "aac", "-dm", dm]),
            "-dm/--downmix can only be 2 or 6 for AC4 and 2 for AAC.",
        );
    }
    assert_error(
        &env.deew(&["-i", "in.wav", "-f", "aac", "-dn", "-27"]),
        "custom dialnorm is only supported for DD, DDP, DDP Atmos, TrueHD, TrueHD Atmos and AC4 encoding.",
    );
}

#[test]
fn kept_intermediates_are_not_reused_for_other_settings() {
    let env = env_or_skip!();
    env.media("sur.wav", "7.1", 48000, "pcm_s24le");
    let channels = |name: &str| ffprobe_field(&env.temp().join(name), "channels");
    let thd = |extra: &[&str]| {
        let mut args = vec!["-i", "sur.wav", "-f", "thd", "-r", "speech", "-np", "-k"];
        args.extend(extra);
        let out = env.deew(&args);
        ok(&out);
        stdout(&out)
    };
    thd(&["-dm", "2"]);
    assert_eq!(channels("sur.dm2.wav"), "2");
    let text = thd(&["-dm", "6"]);
    assert!(!text.contains("Intermediate already exists"), "{text}");
    assert_eq!(channels("sur.dm6.wav"), "6");
    assert_eq!(
        opt(&env.run("dee_dthd_encoder"), "--presentation"),
        "6ch:drc_profile=speech"
    );
    // the same settings again reuse the wav
    let text = thd(&["-dm", "6"]);
    assert!(text.contains("Intermediate already exists"), "{text}");
    // a plain run and a -dl run have wavs of their own
    thd(&[]);
    assert_eq!(channels("sur.wav"), "8");
    let text = thd(&["-dl"]);
    assert!(!text.contains("Intermediate already exists"), "{text}");
    assert!(env.temp().join("sur.dl.wav").exists());
    thd(&["-dm", "6", "-dl"]);
    assert_eq!(channels("sur.dm6.dl.wav"), "6");
    // DD takes the plain one: DEE leaves the LFE out, ffmpeg does not
    let out = env.deew(&["-i", "sur.wav", "-f", "dd", "-dl", "-k"]);
    ok(&out);
    assert!(stdout(&out).contains("Intermediate already exists"));
}

#[test]
fn thd_without_drc_runs_through_dee_shim() {
    let env = env_or_skip!();
    env.media("sur.wav", "7.1", 48000, "pcm_s24le");
    // none is the default
    let out = env.deew(&["-i", "sur.wav", "-f", "thd"]);
    ok(&out);
    let shim = env.dshim_run().unwrap();
    assert_eq!(shim[0], "dthd_encoder");
    assert_eq!(
        opt(&shim, "--binary"),
        env.dee().join("dee_dthd_encoder").to_str().unwrap()
    );
    assert!(!shim.iter().any(|a| a == "--shim"));
    assert_eq!(opt(&shim, "--drc"), "none");
    // the native command keeps a valid profile and gets the same options
    let args = env.run("dee_dthd_encoder");
    let rest: Vec<String> = shim[shim.iter().position(|a| a == "--").unwrap() + 1..].to_vec();
    assert_eq!(rest, args);
    assert_eq!(opt(&args, "--presentation"), "8ch:drc_profile=film_light");
    assert_dee_temp(&env, opt(&args, "--temp-dir"));
    // the dshim line in front of DEE's output does not disturb the parsing
    assert!(stdout(&out).contains("finished: sur.wav"));
    assert!(env.out().join("sur.thd").exists());
    assert!(!env.out().join("sur.thd.log.html").exists());
    assert!(temp_is_empty(&env));
}

#[test]
fn ddp_atmos_with_dee_shim() {
    let env = env_or_skip!();
    env.truehd("atmos.thd");
    let out = env.deew(&["-i", "atmos.thd", "-f", "ddp-atmos"]);
    ok(&out);
    let text = stdout(&out);
    assert_eq!(summary_row(&text, "Format"), "DDP Atmos");
    assert_eq!(last_summary_row(&text, "Channels"), "Atmos");
    assert_eq!(summary_row(&text, "Bitrate"), "1024 kbps");
    assert_eq!(summary_row(&text, "dee_shim version"), "0.5.0+g790d050");
    assert!(!text.contains("dee_shim wasn't found"), "{text}");

    // truehdd decodes into the temp directory
    let truehdd = env.truehdd_run().unwrap();
    assert_eq!(truehdd[..3], ["--log-format", "json", "decode"]);
    assert!(has(&truehdd, "--progress"));
    assert_eq!(opt(&truehdd, "--presentation"), "3");
    assert!(has(&truehdd, "--json"));
    assert_eq!(
        opt(&truehdd, "--output-path"),
        env.temp().join("atmos.fg").to_str().unwrap()
    );
    assert_eq!(truehdd.last().unwrap(), "atmos.thd");

    // dee_shim runs the encoder
    let shim = env.dshim_run().unwrap();
    assert_eq!(shim[0], "ddpjoc_encoder");
    assert_eq!(
        opt(&shim, "--binary"),
        env.dee().join("dee_ddpjoc_encoder").to_str().unwrap()
    );
    assert!(!shim.iter().any(|a| a == "--shim"));
    assert_eq!(opt(&shim, "--oamd-as-is"), "on");
    assert_eq!(opt(&shim, "--bitrate"), "1024");
    assert_eq!(opt(&shim, "--layout"), "5.1");
    assert!(!has(&shim, "--drc"));
    let rest: Vec<String> = shim[shim.iter().position(|a| a == "--").unwrap() + 1..].to_vec();
    assert_eq!(rest, env.run("dee_ddpjoc_encoder"));
    assert_eq!(opt(&rest, "-e"), "ddpjoc:drc_profile=none");
    assert_eq!(opt(&rest, "--input-format"), "atmos_mezz");
    assert_eq!(
        opt(&rest, "-i"),
        env.temp().join("atmos.fg.atmos").to_str().unwrap()
    );
    assert_eq!(
        opt(&rest, "-o"),
        env.out().join("atmos.ec3").to_str().unwrap()
    );
    // DEE-6.7 joc encoders have no --temp-dir
    assert!(!has(&rest, "--temp-dir") && !has(&rest, "--data-rate"));
    assert!(env.out().join("atmos.ec3").exists());
    // all three .atmos files are gone
    assert!(temp_is_empty(&env));
}

#[test]
fn warp_mode_and_bed_conform_reach_truehdd() {
    let env = env_or_skip!();
    env.truehd("atmos.thd");
    let out = env.deew(&["-i", "atmos.thd", "-f", "ddp-atmos", "-k"]);
    ok(&out);
    let truehdd = env.truehdd_run().unwrap();
    assert!(!has(&truehdd, "--warp-mode") && !has(&truehdd, "--bed-conform"));
    assert!(env.temp().join("atmos.fg.atmos").exists());
    assert!(!stdout(&out).contains("warp mode"), "{}", stdout(&out));

    // other options: another name, the kept decode is not reused
    fs::remove_file(env.path("bin").join("truehdd.args")).unwrap();
    let out = env.deew(&[
        "-i",
        "atmos.thd",
        "-f",
        "ddp-atmos",
        "-k",
        "-wm",
        "LoRo",
        "-bc",
        "on",
    ]);
    ok(&out);
    let text = stdout(&out);
    assert_eq!(
        summary_row(&text, "truehdd"),
        "warp mode loro, bed conform on"
    );
    let truehdd = env.truehdd_run().unwrap();
    assert_eq!(opt(&truehdd, "--warp-mode"), "loro");
    assert!(has(&truehdd, "--bed-conform"));
    assert_eq!(
        opt(&truehdd, "--output-path"),
        env.temp().join("atmos.wm-loro.bc.fg").to_str().unwrap()
    );
    for ext in ["atmos", "atmos.metadata", "atmos.audio"] {
        assert!(
            env.temp()
                .join(format!("atmos.wm-loro.bc.fg.{ext}"))
                .exists(),
            "{ext}"
        );
    }
    // the same options reuse it
    fs::remove_file(env.path("bin").join("truehdd.args")).unwrap();
    ok(&env.deew(&[
        "-i",
        "atmos.thd",
        "-f",
        "ddp-atmos",
        "-k",
        "-wm",
        "loro",
        "-bc",
        "on",
    ]));
    assert!(env.truehdd_run().is_none());

    // the config sets them, the flags override it
    let config = fs::read_to_string(env.config()).unwrap();
    fs::write(
        env.config(),
        with_defaults(
            &config,
            "truehdd_warp_mode = 'warping'\ntruehdd_bed_conform = true",
        ),
    )
    .unwrap();
    let out = env.deew(&["-i", "atmos.thd", "-f", "thd-atmos", "-k"]);
    ok(&out);
    assert_eq!(
        summary_row(&stdout(&out), "truehdd"),
        "warp mode warping, bed conform on"
    );
    let truehdd = env.truehdd_run().unwrap();
    assert_eq!(opt(&truehdd, "--warp-mode"), "warping");
    assert!(has(&truehdd, "--bed-conform"));
    assert_eq!(
        opt(&truehdd, "--output-path"),
        env.temp().join("atmos.wm-warping.bc.fg").to_str().unwrap()
    );
    fs::remove_file(env.path("bin").join("truehdd.args")).unwrap();
    let out = env.deew(&[
        "-i",
        "atmos.thd",
        "-f",
        "ddp-atmos",
        "-k",
        "-wm",
        "normal",
        "-bc",
        "off",
    ]);
    ok(&out);
    assert_eq!(summary_row(&stdout(&out), "truehdd"), "warp mode normal");
    let truehdd = env.truehdd_run().unwrap();
    assert_eq!(opt(&truehdd, "--warp-mode"), "normal");
    assert!(!has(&truehdd, "--bed-conform"));
    assert_eq!(
        opt(&truehdd, "--output-path"),
        env.temp().join("atmos.wm-normal.fg").to_str().unwrap()
    );
}

#[test]
fn fill_gaps_reaches_truehdd() {
    let env = env_or_skip!();
    env.truehd("atmos.thd");
    // forget the kept decodes and the truehdd calls
    let reset = |env: &Env| {
        for entry in fs::read_dir(env.temp()).unwrap() {
            fs::remove_file(entry.unwrap().path()).unwrap();
        }
        let _ = fs::remove_file(env.path("bin").join("truehdd.args"));
    };
    // on by default
    let out = env.deew(&["-i", "atmos.thd", "-f", "ddp-atmos", "-k"]);
    ok(&out);
    let truehdd = env.truehdd_run().unwrap();
    assert!(has(&truehdd, "--fill-gaps"));
    assert!(opt(&truehdd, "--output-path").ends_with("atmos.fg"));
    assert!(env.temp().join("atmos.fg.atmos").exists());
    // with everything default there is no truehdd row
    assert!(!has_truehdd_row(&stdout(&out)), "{}", stdout(&out));

    // -fg off: no flag, another name, the kept decode is not reused
    fs::remove_file(env.path("bin").join("truehdd.args")).unwrap();
    let out = env.deew(&["-i", "atmos.thd", "-f", "ddp-atmos", "-k", "-fg", "OFF"]);
    ok(&out);
    assert_eq!(summary_row(&stdout(&out), "truehdd"), "fill gaps off");
    let truehdd = env.truehdd_run().unwrap();
    assert!(!has(&truehdd, "--fill-gaps"));
    assert_eq!(
        opt(&truehdd, "--output-path"),
        env.temp().join("atmos").to_str().unwrap()
    );
    assert!(env.temp().join("atmos.atmos").exists());

    // the config turns it off, the flag turns it on
    let config = fs::read_to_string(env.config()).unwrap();
    fs::write(
        env.config(),
        with_defaults(&config, "truehdd_fill_gaps = false"),
    )
    .unwrap();
    reset(&env);
    let out = env.deew(&["-i", "atmos.thd", "-f", "thd-atmos", "-k"]);
    ok(&out);
    assert_eq!(summary_row(&stdout(&out), "truehdd"), "fill gaps off");
    let truehdd = env.truehdd_run().unwrap();
    assert!(!has(&truehdd, "--fill-gaps"));
    assert_eq!(
        opt(&truehdd, "--output-path"),
        env.temp().join("atmos").to_str().unwrap()
    );
    reset(&env);
    let out = env.deew(&["-i", "atmos.thd", "-f", "thd-atmos", "-k", "-fg", "on"]);
    ok(&out);
    assert!(!has_truehdd_row(&stdout(&out)), "{}", stdout(&out));
    let truehdd = env.truehdd_run().unwrap();
    assert!(has(&truehdd, "--fill-gaps"));
    assert!(opt(&truehdd, "--output-path").ends_with("atmos.fg"));
}

#[test]
fn ac4_atmos() {
    let env = env_or_skip!();
    env.truehd("atmos.thd");
    let out = env.deew(&["-i", "atmos.thd", "-f", "ac4-atmos", "-d", "+100ms"]);
    ok(&out);
    assert_eq!(summary_row(&stdout(&out), "Format"), "AC4 Atmos");
    assert_eq!(last_summary_row(&stdout(&out), "Channels"), "Atmos");
    let args = env.run("dee_ac4ajoc_encoder");
    assert_eq!(opt(&args, "--level"), "3");
    assert_eq!(opt(&args, "--data-rate"), "448");
    assert_eq!(opt(&args, "-e"), "drc_profile=none");
    // 100 ms minus the 2048 sample delay of the AC-4 encoder
    assert_eq!(opt(&args, "--add-silence"), "0.057333:0");
    assert!(!has(&args, "--temp-dir") && !has(&args, "--input-format"));
    assert!(env.out().join("atmos.ac4").exists());
    assert!(temp_is_empty(&env));
    // no dee_shim for AC4
    assert!(env.dshim_run().is_none());
}

#[test]
fn truehdd_failure_is_a_job_error() {
    let env = env_or_skip!();
    env.truehd("atmos.thd");
    let out = env.deew_env(
        &["-i", "atmos.thd", "-f", "ddp-atmos"],
        &[("FAKE_FAIL_TOOL", "truehdd")],
    );
    assert_error(&out, "truehdd failed (exit code 4): bad stream");
    assert!(env.last_run("dee_ddpjoc_encoder").is_none());
}

#[test]
fn measure_only_runs_the_measurement_tool() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    let file = env.path("events.jsonl");
    // the encoders are not even needed
    for tool in DEE_TOOLS.iter().filter(|t| **t != "dee_measure_loudness") {
        fs::remove_file(env.dee().join(tool)).unwrap();
    }
    let out = env.deew_env(
        &["-i", "in.wav", "-mo", "-f", "thd"],
        &[("DEEW_EVENTS_FILE", file.to_str().unwrap())],
    );
    ok(&out);
    let text = stdout(&out);
    let args = env.run("dee_measure_loudness");
    assert_eq!(
        opt(&args, "-i"),
        env.temp().join("in.wav").to_str().unwrap()
    );
    // no output
    assert!(!env.out().join("in.thd").exists() && !env.out().join("in.ec3").exists());
    // the output section is not shown
    assert!(!text.contains("Dialnorm"), "{text}");
    assert!(!text.contains("Bitrate"), "{text}");
    assert!(temp_is_empty(&env));
    let all = events(&file);
    assert!(
        all.iter()
            .any(|e| e["type"] == "progress" && e["stage"] == "measure" && e["db"] == -23)
    );
    assert!(!all.iter().any(|e| e["stage"] == "encode"));
    assert!(
        text.contains("finished: in.wav (-23 dB, level-gated) - took "),
        "{text}"
    );
}

#[test]
fn old_tools_are_refused_when_the_job_uses_them() {
    let env = env_or_skip!();
    env.media("sur.wav", "7.1", 48000, "pcm_s24le");
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    let shim = |version: &str| {
        write_script(
            &env.path("bin/dee_shim"),
            &FAKE_DSHIM.replace("v0.5.0+g790d050", version),
        );
    };
    // 0.4.x lacks `--unpadded` (it has `--unpadded-wav`): refused now
    shim("v0.4.0+g790d050");
    assert_error(
        &env.deew(&["-i", "sur.wav"]),
        "dee_shim 0.4.0+g790d050 is too old, deew needs 0.5.0 or newer: update it with -gt",
    );
    // 7.1 DDP with the standard profile, and -mo of 7.1, run dee_shim
    shim("v0.3.0+gabcdef");
    for args in [&["-i", "sur.wav"][..], &["-i", "sur.wav", "-mo"][..]] {
        assert_error(
            &env.deew(args),
            "dee_shim 0.3.0+gabcdef is too old, deew needs 0.5.0 or newer: update it with -gt",
        );
    }
    // so does DD and DDP of a 5.0 source, on the pipe too
    env.media("five.wav", "5.0", 48000, "pcm_s24le");
    for pipe in [false, true] {
        env.set_pipe(pipe);
        assert_error(
            &env.deew(&["-i", "five.wav"]),
            "dee_shim 0.3.0+gabcdef is too old, deew needs 0.5.0 or newer: update it with -gt",
        );
    }
    env.set_pipe(false);
    ok(&env.deew(&["-i", "five.wav", "-dm", "2"]));
    // a job without dee_shim is not affected
    ok(&env.deew(&["-i", "in.wav"]));
    ok(&env.deew(&["-i", "sur.wav", "--ddp-mode", "bluray"]));
    // a version that can't be read
    write_script(&env.path("bin/dee_shim"), "#!/bin/sh\necho nothing\n");
    assert_error(
        &env.deew(&["-i", "sur.wav"]),
        "can't read the version of dee_shim, deew needs 0.5.0 or newer: update it with -gt",
    );
    // newer is fine, also with more digits
    shim("v0.10.1");
    ok(&env.deew(&["-i", "sur.wav"]));
    // truehdd: Atmos decoding runs it
    let truehdd = |version: &str| {
        write_script(
            &env.path("bin/truehdd"),
            &FAKE_TRUEHDD.replace("truehdd 0.8.0", &format!("truehdd {version}")),
        );
    };
    shim("v0.5.0+g790d050");
    env.truehd("atmos.thd");
    truehdd("0.7.1");
    assert_error(
        &env.deew(&["-i", "atmos.thd", "-f", "ddp-atmos"]),
        "truehdd 0.7.1 is too old, deew needs 0.8.0 or newer: update it with -gt",
    );
    write_script(&env.path("bin/truehdd"), "#!/bin/sh\nexit 0\n");
    assert_error(
        &env.deew(&["-i", "atmos.thd", "-f", "ddp-atmos"]),
        "can't read the version of truehdd, deew needs 0.8.0 or newer: update it with -gt",
    );
}

#[test]
fn delay_in_the_file_name() {
    let env = env_or_skip!();
    env.media("x DELAY -24ms.wav", "5.1", 48000, "pcm_s24le");
    ok(&env.deew(&["-i", "x DELAY -24ms.wav"]));
    let args = env.run("dee_ddp_encoder");
    // trimmed, 24 ms plus the 256 sample shift of the encoder; the output
    // name has no DELAY part
    assert_eq!(opt(&args, "--start"), "0.029333");
    assert!(!has(&args, "--add-silence"));
    assert!(env.out().join("x.ec3").exists());
}

#[test]
fn delay_argument_overrides() {
    let env = env_or_skip!();
    env.media("d DELAY -24ms.wav", "5.1", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "d DELAY -24ms.wav", "-d=+10@pal"]);
    ok(&out);
    assert_eq!(summary_row(&stdout(&out), "Delay"), "400ms");
    let args = env.run("dee_ddp_encoder");
    assert_eq!(opt(&args, "--add-silence"), "0.394667:0");
    assert!(!has(&args, "--start"));
}

#[test]
fn delay_options_per_format() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    // no compensation for TrueHD
    ok(&env.deew(&["-i", "in.wav", "-f", "thd", "-d=-24ms"]));
    assert_eq!(opt(&env.run("dee_dthd_encoder"), "--start"), "0.024");
    ok(&env.deew(&["-i", "in.wav", "-f", "thd", "-d", "+0ms"]));
    let args = env.run("dee_dthd_encoder");
    assert!(!has(&args, "--start") && !has(&args, "--add-silence"));
    // AAC: 1600 samples (+32 for DEE's downmix of the 5.1), AC4: 2048 samples
    ok(&env.deew(&["-i", "in.wav", "-f", "aac", "-d", "+1s"]));
    assert_eq!(opt(&env.run("dee_aac_encoder"), "--add-silence"), "0.966:0");
    ok(&env.deew(&["-i", "in.wav", "-f", "aac", "-d", "+0ms"]));
    let args = env.run("dee_aac_encoder");
    assert_eq!(opt(&args, "--start"), "0.034");
    assert!(!has(&args, "--add-silence"));
    ok(&env.deew(&["-i", "in.wav", "-f", "ac4", "-d", "+0ms"]));
    let args = env.run("dee_ac4_encoder");
    assert_eq!(opt(&args, "--start"), "0.042667");
    assert!(!has(&args, "--add-silence"));
}

#[test]
fn failing_tool_is_a_job_error() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    let out = env.deew_env(
        &["-i", "in.wav"],
        &[
            ("FAKE_FAIL_TOOL", "dee_ddp_encoder"),
            ("FAKE_ERROR", "[boom] failed"),
        ],
    );
    assert_error(&out, "dee_ddp_encoder failed (exit code 1): [boom] failed");
    // the error is only reported once and the temp files are removed
    let text = stdout(&out);
    assert_eq!(text.matches("[boom] failed").count(), 1, "{text}");
    assert!(!env.out().join("in.ec3").exists());
    assert!(temp_is_empty(&env));
}

#[test]
fn one_failing_job_does_not_stop_the_others() {
    let env = env_or_skip!();
    env.media("a.wav", "5.1", 48000, "pcm_s24le");
    env.media("b.wav", "5.1", 48000, "pcm_s24le");
    // a tool that fails on the first input only
    let tool = env.dee().join("dee_ddp_encoder");
    fs::remove_file(&tool).unwrap();
    write_script(
        &tool,
        &FAKE_DEE.replace(
            "if [ \"$FAKE_FAIL_TOOL\" = \"$tool\" ]",
            "case \"$input\" in *a.wav) fail \"a is bad\" ;; esac\nif [ \"$FAKE_FAIL_TOOL\" = \"$tool\" ]",
        ),
    );
    let out = env.deew(&["-i", "a.wav", "b.wav", "-in", "1"]);
    assert_error(&out, "dee_ddp_encoder failed (exit code 1): a is bad");
    assert!(env.out().join("b.ec3").exists());
    assert!(!env.out().join("a.ec3").exists());
    // each job reports once, and the error is not repeated at the end
    let text = stdout(&out);
    assert_eq!(text.matches("a is bad").count(), 1, "{text}");
    assert!(
        text.contains("failed: a.wav - dee_ddp_encoder failed"),
        "{text}"
    );
    assert!(text.contains("finished: b.wav (-23 dB) - took "), "{text}");
    assert!(!text.contains("ERROR:"), "{text}");
    assert!(!text.contains("in queue"), "{text}");
}

impl Env {}

/// Parse the lines of an events file.
fn events(path: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l}: {e}")))
        .collect()
}

#[test]
fn events_file_describes_an_encode() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    let file = env.path("events.jsonl");
    let out = env.deew_env(
        &["-i", "in.wav"],
        &[("DEEW_EVENTS_FILE", file.to_str().unwrap())],
    );
    ok(&out);
    let all = events(&file);
    assert_eq!(all[0]["type"], "hello");
    assert_eq!(all[0]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(all[1]["type"], "jobs");
    assert_eq!(all[1]["files"], serde_json::json!(["in.wav"]));
    let progress: Vec<_> = all.iter().filter(|e| e["type"] == "progress").collect();
    assert!(progress.iter().all(|e| e["job"] == 0));
    assert_eq!(progress[0]["stage"], "starting");
    assert!(progress.iter().any(|e| e["stage"] == "ffmpeg"));
    assert!(progress.iter().any(|e| e["stage"] == "measure"));
    assert!(
        progress
            .iter()
            .any(|e| e["stage"] == "encode" && e["db"] == -23)
    );
    assert!(!progress.iter().any(|e| e["stage"] == "decode"));
    assert!(progress.iter().any(|e| e["percent"] == 100.0));
    // DEE's one percentage over two steps becomes 0 to 100 per step (the
    // events are throttled, so the values in between may be missing)
    let percents = |stage: &str| -> Vec<f64> {
        progress
            .iter()
            .filter(|e| e["stage"] == stage)
            .filter_map(|e| e["percent"].as_f64())
            .collect()
    };
    let measure = percents("measure");
    assert!(measure.contains(&100.0), "{measure:?}");
    let encode = percents("encode");
    assert_eq!(encode[0], 0.0, "{encode:?}");
    assert!(encode.contains(&100.0), "{encode:?}");
    let last = all.last().unwrap();
    assert_eq!(last["type"], "done");
    assert_eq!(last["job"], 0);
    assert_eq!(last["result"], "finished");
    assert!(last["took"].is_u64(), "{last}");
    assert!(last.get("error").is_none());
    // the result line reaches the terminal log
    assert!(
        stdout(&out).contains("finished: in.wav (-23 dB) - took "),
        "{}",
        stdout(&out)
    );
}

#[test]
fn container_truehd_is_piped_from_ffmpeg_into_truehdd() {
    let env = env_or_skip!();
    env.mka("atmos.mka", false);
    let out = env.deew(&["-i", "atmos.mka", "-f", "ddp-atmos", "-la"]);
    ok(&out);
    let text = stdout(&out);
    assert!(
        text.contains(
            "ffmpeg -v error -nostdin -i atmos.mka -map 0:a:0 -c copy -f truehd - | truehdd --log-format json decode "
        ) && text.contains("--output-path "),
        "{text}"
    );
    // truehdd reads stdin, which got the stream
    assert_eq!(env.truehdd_run().unwrap().last().unwrap(), "-");
    let bytes: u64 = fs::read_to_string(env.path("bin").join("truehdd.stdin"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(bytes > 100, "{bytes}");
    assert!(env.out().join("atmos.ec3").exists());
    assert!(temp_is_empty(&env));
    let out = env.deew(&["-i", "atmos.mka", "-f", "ddp-atmos"]);
    assert!(stdout(&out).contains("-i [input] -map 0:a:0 -c copy -f truehd - | truehdd --log-format json decode --presentation 3 --json --progress --fill-gaps --output-path [output] -"));
}

#[test]
fn dtsx_file_goes_through_harletty_into_ddp_atmos() {
    let env = env_or_skip!();
    env.dts("x.dts");
    let out = env.deew(&["-i", "x.dts", "-f", "ddp-atmos"]);
    ok(&out);
    let text = stdout(&out);
    assert_eq!(summary_row(&text, "harletty version"), "0.10.0");
    assert_eq!(summary_row(&text, "harletty"), "bed conform on");
    // the experimental presentation is a warning
    assert!(
        text.contains("WARNING: x.dts: DTS:X-7.1.4+3 (ObjectsD0) is decoded experimentally by harletty, check the result."),
        "{text}"
    );
    // a raw file is detected and decoded directly
    let info = env.harletty_run("info").unwrap();
    assert_eq!(info, ["--loglevel", "off", "info", "--json", "x.dts"]);
    let decode = env.harletty_run("decode").unwrap();
    assert_eq!(
        decode[..11],
        [
            "--log-format",
            "json",
            "--loglevel",
            "info",
            "decode",
            "--codec",
            "dts",
            "--threads",
            "0",
            "--bed-conform",
            "--output-path"
        ]
    );
    assert_eq!(
        opt(&decode, "--output-path"),
        env.temp().join("x.bc").to_str().unwrap()
    );
    assert_eq!(decode.last().unwrap(), "x.dts");
    assert!(!has(&decode, "--warp-mode") && !has(&decode, "--progress"));
    assert!(!has(&decode, "--fill-gaps"));
    assert!(env.truehdd_run().is_none());
    // from the .atmos on it is a TrueHD Atmos source
    let shim = env.dshim_run().unwrap();
    assert_eq!(shim[0], "ddpjoc_encoder");
    let rest: Vec<String> = shim[shim.iter().position(|a| a == "--").unwrap() + 1..].to_vec();
    assert_eq!(opt(&rest, "--input-format"), "atmos_mezz");
    assert_eq!(
        opt(&rest, "-i"),
        env.temp().join("x.bc.atmos").to_str().unwrap()
    );
    assert!(env.out().join("x.ec3").exists());
    // all three .atmos files are gone
    assert!(temp_is_empty(&env));
}

#[test]
fn thd_atmos_runs_dthd_through_dee_shim() {
    let env = env_or_skip!();
    env.mka("atmos.mka", false);
    let out = env.deew(&["-i", "atmos.mka", "-f", "thd-atmos", "-r", "speech", "-la"]);
    ok(&out);
    let text = stdout(&out);
    assert_eq!(summary_row(&text, "Format"), "TrueHD Atmos");
    assert_eq!(summary_row(&text, "Bitrate"), "N/A");
    assert_eq!(last_summary_row(&text, "Channels"), "Atmos");
    // decode like the other Atmos formats, then dthd through the shim
    assert!(
        text.contains(" - | truehdd --log-format json decode "),
        "{text}"
    );
    let shim = env.dshim_run().unwrap();
    assert_eq!(shim[0], "dthd_encoder");
    assert_eq!(
        opt(&shim, "--binary"),
        env.dee().join("dee_dthd_encoder").to_str().unwrap()
    );
    assert_eq!(opt(&shim, "--oamd-as-is"), "on");
    assert_eq!(opt(&shim, "--as-is"), "on");
    assert_eq!(opt(&shim, "--drc"), "speech");
    let args = env.run("dee_dthd_encoder");
    let rest: Vec<String> = shim[shim.iter().position(|a| a == "--").unwrap() + 1..].to_vec();
    assert_eq!(rest, args);
    assert_eq!(
        opt(&args, "--presentation"),
        "atmos:number_of_elements=16:legacy_authoring=0"
    );
    assert_eq!(opt(&args, "--input-format"), "atmos_mezz");
    assert_eq!(
        opt(&args, "-i"),
        env.temp().join("atmos.fg.atmos").to_str().unwrap()
    );
    assert_eq!(
        opt(&args, "-o"),
        env.out().join("atmos.thd").to_str().unwrap()
    );
    // the TrueHD encoder takes a temp dir; no delay compensation
    assert_dee_temp(&env, opt(&args, "--temp-dir"));
    assert!(!has(&args, "--start") && !has(&args, "--add-silence"));
    assert!(env.out().join("atmos.thd").exists());
    // DEE's log and mll are cleaned up, the temp dir is empty
    assert!(!env.out().join("atmos.thd.log.html").exists());
    assert!(!env.out().join("atmos.thd.mll").exists());
    assert!(temp_is_empty(&env));
}

#[test]
fn five_and_seven_channel_inputs_get_a_silent_lfe_slot() {
    let env = env_or_skip!();
    // 5.0: a real 5.0 DDP by the 5.0 layout of dee_shim, the wav has the 5 channels
    env.media("five.wav", "5.0", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "five.wav", "-k", "-la"]);
    ok(&out);
    let text = stdout(&out);
    assert!(
        text.contains("pan=5.0|c0=c0|c1=c1|c2=c2|c3=c3|c4=c4"),
        "{text}"
    );
    assert_eq!(
        ffprobe_field(&env.temp().join("five.5ch.wav"), "channels"),
        "5"
    );
    assert_eq!(last_summary_row(&text, "Channels"), "5.0");
    let shim = env.dshim_run().unwrap();
    assert_eq!(opt(&shim, "--layout"), "5.0");
    assert!(has(&shim, "--unpadded"));
    assert!(!has(&shim, "--mode"));
    assert_eq!(opt(&shim, "--bitrate"), "1024");
    // the native options are the plain ones, the data rate is the shim's
    assert_eq!(opt(&shim, "-e"), "ddp:drc_profile=none:lfe_on=0");
    assert!(!has(&shim, "--data-rate") && !has(&shim, "-c"));
    assert!(opt(&shim, "-i").ends_with("five.5ch.wav"));
    assert!(env.last_run("dee_ddp_encoder").is_some());
    // DD as well, at another bitrate
    ok(&env.deew(&["-i", "five.wav", "-f", "dd", "-b", "448"]));
    let shim = env.dshim_run().unwrap();
    assert_eq!(opt(&shim, "--mode"), "dd");
    assert_eq!(opt(&shim, "--layout"), "5.0");
    assert_eq!(opt(&shim, "--bitrate"), "448");
    assert_eq!(opt(&shim, "-e"), "dd:drc_profile=none:lfe_on=0");
    // the pipe: raw PCM of the 5 channels, --unpadded too (DD and DDP)
    env.set_pipe(true);
    ok(&env.deew(&["-i", "five.wav"]));
    let shim = env.dshim_run().unwrap();
    assert_eq!(opt(&shim, "--layout"), "5.0");
    assert!(has(&shim, "--unpadded"));
    assert!(
        opt(&shim, "--input-format").contains("channels=5"),
        "{shim:?}"
    );
    assert_eq!(opt(&shim, "-e"), "ddp:drc_profile=none:lfe_on=0");
    ok(&env.deew(&["-i", "five.wav", "-f", "dd"]));
    let shim = env.dshim_run().unwrap();
    assert!(has(&shim, "--unpadded"));
    assert!(opt(&shim, "--input-format").contains("channels=5"));
    env.set_pipe(false);
    // a stereo downmix has no LFE to remove: DEE alone
    fs::remove_file(env.path("bin").join("dee_shim.args")).ok();
    ok(&env.deew(&["-i", "five.wav", "-dm", "2"]));
    let args = env.run("dee_ddp_encoder");
    assert_eq!(opt(&args, "-e"), "ddp:drc_profile=none");
    assert_eq!(opt(&args, "-c"), "stereo");
    assert!(env.dshim_run().is_none());
    // 5.1 with -dl is not a 5-channel source: plain DEE
    env.media("fivone.wav", "5.1", 48000, "pcm_s24le");
    ok(&env.deew(&["-i", "fivone.wav", "-dl"]));
    assert!(env.dshim_run().is_none());
    assert_eq!(
        opt(&env.run("dee_ddp_encoder"), "-e"),
        "ddp:drc_profile=none:lfe_on=0"
    );

    // 7.0 (FL FR FC BL BR SL SR): side pair to Ls/Rs, back pair to Lrs/Rrs
    env.media("seven.wav", "7.0", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "seven.wav", "-k", "-la"]);
    ok(&out);
    let text = stdout(&out);
    assert!(
        text.contains("pan=7.0|c0=c0|c1=c1|c2=c2|c3=c5|c4=c6|c5=c3|c6=c4"),
        "{text}"
    );
    // no LFE slot: the wav has the 7 channels of the layout, read with --unpadded
    let wav = env.temp().join("seven.7ch.wav");
    assert_eq!(ffprobe_field(&wav, "channels"), "7");
    assert_eq!(last_summary_row(&text, "Channels"), "7.0");
    assert_eq!(summary_row(&text, "Profile"), "Standard (dee_shim)");
    let shim = env.dshim_run().unwrap();
    assert_eq!(opt(&shim, "--layout"), "7.0/eac3");
    assert!(has(&shim, "--unpadded"));
    assert!(env.out().join("seven.ec3").exists());
    // --ddp-mode bluray: the Blu-ray 7.0 layout of dee_shim (AC-3 core)
    fs::remove_file(env.path("bin").join("dee_shim.args")).ok();
    let out = env.deew(&["-i", "seven.wav", "--ddp-mode", "bluray", "-b", "1100"]);
    ok(&out);
    assert_eq!(summary_row(&stdout(&out), "Profile"), "Blu-ray");
    let shim = env.dshim_run().unwrap();
    assert_eq!(opt(&shim, "--layout"), "7.0");
    assert_eq!(opt(&shim, "--bitrate"), "1024");
    assert!(env.out().join("seven.eb3").exists());
    // 7.1 with -dl is the same layout, the LFE slot is left out of the wav too
    env.media("eight.wav", "7.1", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "eight.wav", "-dl", "-k"]);
    ok(&out);
    let text = stdout(&out);
    assert!(
        text.contains("pan=7.0|c0=c0|c1=c1|c2=c2|c3=c6|c4=c7|c5=c4|c6=c5"),
        "{text}"
    );
    assert_eq!(
        ffprobe_field(&env.temp().join("eight.7ch.wav"), "channels"),
        "7"
    );
    assert_eq!(opt(&env.dshim_run().unwrap(), "--layout"), "7.0/eac3");
    // the pipe: raw PCM of the 7 channels, --unpadded too (both profiles)
    env.set_pipe(true);
    ok(&env.deew(&["-i", "seven.wav"]));
    let shim = env.dshim_run().unwrap();
    assert!(
        opt(&shim, "--input-format").contains("channels=7"),
        "{shim:?}"
    );
    assert!(has(&shim, "--unpadded"));
    ok(&env.deew(&["-i", "seven.wav", "--ddp-mode", "bluray", "-b", "1100"]));
    let shim = env.dshim_run().unwrap();
    assert_eq!(opt(&shim, "--layout"), "7.0");
    assert!(opt(&shim, "--input-format").contains("channels=7"));
    assert!(has(&shim, "--unpadded"));
    env.set_pipe(false);
    // downmix from 7.0 (not a 5-channel source: DEE alone)
    ok(&env.deew(&["-i", "seven.wav", "-dm", "6"]));
    let args = env.run("dee_ddp_encoder");
    assert_eq!(opt(&args, "-c"), "5.1");
    assert_eq!(opt(&args, "-e"), "ddp:drc_profile=none:lfe_on=0");
    ok(&env.deew(&["-i", "seven.wav", "-f", "dd"]));
    assert_eq!(
        opt(&env.run("dee_ddp_encoder"), "-e"),
        "dd:drc_profile=none:lfe_on=0"
    );
    // TrueHD can't leave the LFE out
    let out = env.deew(&["-i", "seven.wav", "-f", "thd", "-r", "speech"]);
    ok(&out);
    let text = stdout(&out);
    assert!(
        text.contains("TrueHD can't leave out the LFE channel, it is kept silent."),
        "{text}"
    );
    assert_eq!(last_summary_row(&text, "Channels"), "7.1 (silent LFE)");
    assert_eq!(
        opt(&env.run("dee_dthd_encoder"), "--presentation"),
        "8ch:drc_profile=speech"
    );
}

/// Start deew like [`Env::deew_env`] without waiting for it.
fn spawn_deew(env: &Env, args: &[&str]) -> std::process::Child {
    let out = env.out();
    spawn_retry(
        command(env.bin())
            .args(["-np", "-o", out.to_str().unwrap()])
            .args(args)
            .current_dir(env.work())
            .env("XDG_CONFIG_HOME", env.path("xdg"))
            .env("FAKE_SLOW", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )
}

fn wait_for(path: &Path) {
    for _ in 0..400 {
        if path.exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("{} did not appear", path.display());
}

fn interrupt(child: &std::process::Child, signal: i32) {
    // SAFETY: kill(2) on the PID of our own child process.
    assert_eq!(unsafe { libc::kill(child.id() as i32, signal) }, 0);
}

fn temp_files(env: &Env) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(env.temp())
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn interrupt_removes_partial_output_and_temp_files() {
    let env = env_or_skip!();
    for name in ["a_slow.wav", "b.wav"] {
        let wav = env.media(name, "5.1", 48000, "pcm_s24le");
        assert!(wav.exists());
    }
    let mut child = spawn_deew(&env, &["-i", "a_slow.wav", "b.wav", "-in", "1", "-kl"]);
    wait_for(&env.out().join("a_slow.ec3"));
    interrupt(&child, libc::SIGINT);
    let out = {
        let status = child.wait().unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(child.stdout.as_mut().unwrap(), &mut text).unwrap();
        (status, text)
    };
    assert_eq!(out.0.code(), Some(130), "{}", out.1);
    assert!(out.1.contains("interrupted, stopping"), "{}", out.1);
    assert!(
        out.1
            .contains("interrupted: 0 jobs finished, 1 stopped, 1 not started"),
        "{}",
        out.1
    );
    // nothing of the running job is left, the other one never started
    assert!(!env.out().join("a_slow.ec3").exists());
    assert!(!env.out().join("b.ec3").exists());
    assert!(temp_files(&env).is_empty(), "{:?}", temp_files(&env));
    // the report of the stopped job says so, the other job has none
    let log = fs::read_to_string(env.out().join("a_slow.deew-log.html")).unwrap();
    assert!(log.contains("interrupted"));
    assert!(!env.out().join("b.deew-log.html").exists());
}

// ---------------------------------------------------------------------------
// ffmpeg piped straight into DEE (`pipe = true`)

/// What a fake tool read from its stdin, in bytes.
fn piped_bytes(env: &Env, tool: &str) -> u64 {
    fs::read_to_string(env.dee().join(format!("{tool}.stdin")))
        .unwrap_or_else(|e| panic!("{tool} read no pipe: {e}"))
        .trim()
        .parse()
        .unwrap()
}

#[test]
fn piped_encoders_and_measuring() {
    let env = env_or_skip!();
    env.set_pipe(true);
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    for (format, tool) in [
        ("dd", "dee_ddp_encoder"),
        ("ac4", "dee_ac4_encoder"),
        ("aac", "dee_aac_encoder"),
    ] {
        let out = env.deew(&["-i", "in.wav", "-f", format]);
        ok(&out);
        let args = env.run(tool);
        assert_eq!(opt(&args, "-i"), "/dev/stdin", "{format}");
        assert!(
            opt(&args, "--input-format").starts_with("pcm_s24le:"),
            "{format}"
        );
        assert!(piped_bytes(&env, tool) > 0, "{format}");
        assert!(temp_is_empty(&env), "{format}: {:?}", temp_files(&env));
    }
    // -mo: dee_measure_loudness reads the pipe too
    let out = env.deew(&["-i", "in.wav", "-mo"]);
    ok(&out);
    let args = env.run("dee_measure_loudness");
    assert_eq!(opt(&args, "-i"), "/dev/stdin");
    assert_eq!(piped_bytes(&env, "dee_measure_loudness"), 2 * 48000 * 6 * 3);
    assert!(temp_is_empty(&env), "{:?}", temp_files(&env));
    // 7.1 is measured by dee_shim measure_loudness
    env.media("in8.wav", "7.1", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "in8.wav", "-mo"]);
    ok(&out);
    assert!(stdout(&out).contains("-23"), "{}", stdout(&out));
    let args = env.run("dee_measure_loudness");
    assert_eq!(opt(&args, "-i"), "/dev/stdin");
    assert!(opt(&args, "--input-format").contains("channels=8"));
    assert_eq!(opt(&env.dshim_run().unwrap(), "--layout"), "7.1");
    assert_eq!(piped_bytes(&env, "dee_measure_loudness"), 2 * 48000 * 8 * 3);
    assert!(temp_is_empty(&env), "{:?}", temp_files(&env));
}

// ---------------------------------------------------------------------------
// AC4 IMS and Atmos masters (ADM BWF, DAMF)

impl Env {
    /// A minimal ADM BWF: the headers are all deew looks at. `axml` comes
    /// after the data like in real files.
    fn adm(&self, name: &str) -> PathBuf {
        fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
            let mut v = id.to_vec();
            v.extend((body.len() as u32).to_le_bytes());
            v.extend(body);
            if body.len() % 2 == 1 {
                v.push(0);
            }
            v
        }
        let mut fmt = Vec::new();
        fmt.extend(1u16.to_le_bytes());
        fmt.extend(2u16.to_le_bytes());
        fmt.extend(48000u32.to_le_bytes());
        fmt.extend((48000u32 * 6).to_le_bytes());
        fmt.extend(6u16.to_le_bytes());
        fmt.extend(24u16.to_le_bytes());
        let mut body = b"WAVE".to_vec();
        for c in [
            chunk(b"fmt ", &fmt),
            chunk(b"chna", &[0; 4]),
            chunk(b"data", &[0; 6000]),
            chunk(b"axml", b"<ebuCoreMain/>"),
        ] {
            body.extend(c);
        }
        let mut file = b"RIFF".to_vec();
        file.extend((body.len() as u32).to_le_bytes());
        file.extend(body);
        let path = self.work().join(name);
        fs::write(&path, file).unwrap();
        path
    }

    /// A DAMF set (`.atmos`, `.atmos.metadata`, `.atmos.audio`) in `dir`.
    fn damf(&self, dir: &Path, name: &str, parts: bool) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(format!("{name}.atmos"));
        fs::write(
            &path,
            format!(
                "version: 0.5.1\npresentations:\n  - type: home\n    metadata: {name}.atmos.metadata\n    audio: {name}.atmos.audio\n"
            ),
        )
        .unwrap();
        if parts {
            fs::write(dir.join(format!("{name}.atmos.metadata")), "m").unwrap();
            fs::write(dir.join(format!("{name}.atmos.audio")), "a").unwrap();
        }
        path
    }
}

#[test]
fn ac4_ims_from_51() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    let out = env.deew(&["-i", "in.wav", "-f", "ac4-ims", "-d", "+100ms"]);
    ok(&out);
    let text = stdout(&out);
    assert_eq!(summary_row(&text, "Format"), "AC4 IMS");
    assert_eq!(last_summary_row(&text, "Channels"), "immersive stereo");
    assert_eq!(last_summary_row(&text, "Bitrate"), "256 kbps");
    assert!(!text.contains("│ Mode"), "{text}");
    let args = env.run("dee_ac4ims_encoder");
    assert_eq!(opt(&args, "--input-format"), "wav");
    assert_eq!(
        opt(&args, "-i"),
        env.temp().join("in.wav").to_str().unwrap()
    );
    assert_eq!(opt(&args, "--data-rate"), "256");
    assert_eq!(opt(&args, "-e"), "drc_profile=none");
    assert_eq!(opt(&args, "--loudness-management"), "measure_only");
    assert_eq!(opt(&args, "--add-silence"), "0.057333:0");
    for unknown in ["--temp-dir", "--output-manifest", "-c"] {
        assert!(!has(&args, unknown), "{unknown}");
    }
    assert!(env.out().join("in.ac4").exists());
    assert!(temp_is_empty(&env));
    // no dee_shim, no truehdd
    assert!(env.dshim_run().is_none() && env.truehdd_run().is_none());
    // bitrate and DRC, the underscore spelling and the case
    let out = env.deew(&["-i", "in.wav", "-f", "AC4_IMS", "-b", "96", "-r", "speech"]);
    ok(&out);
    let args = env.run("dee_ac4ims_encoder");
    assert_eq!(opt(&args, "--data-rate"), "96");
    assert_eq!(opt(&args, "-e"), "drc_profile=speech");
}

#[test]
fn adm_bwf_master_goes_straight_to_dee() {
    let env = env_or_skip!();
    let adm = env.adm("film.wav");
    let adm = adm.to_str().unwrap();
    // ddp-atmos: the shim and encoder of the TrueHD Atmos path, no truehdd or ffmpeg
    let out = env.deew(&["-i", adm, "-f", "ddp-atmos", "-la"]);
    ok(&out);
    let text = stdout(&out);
    assert_eq!(summary_row(&text, "Source"), "ADM BWF Atmos master");
    assert!(!text.contains("│ Bit depth"), "{text}");
    assert!(
        !text.contains("ffmpeg -") && !text.contains("truehdd decode"),
        "{text}"
    );
    assert!(env.truehdd_run().is_none());
    let shim = env.dshim_run().unwrap();
    assert_eq!(opt(&shim, "--oamd-as-is"), "on");
    let rest: Vec<String> = shim[shim.iter().position(|a| a == "--").unwrap() + 1..].to_vec();
    assert_eq!(opt(&rest, "--input-format"), "atmos_mezz");
    assert_eq!(opt(&rest, "-i"), adm);
    assert!(env.out().join("film.ec3").exists());
    // the master is never removed
    assert!(Path::new(adm).exists());
    assert!(temp_is_empty(&env));
    // the others
    for (format, tool) in [
        ("thd-atmos", "dee_dthd_encoder"),
        ("ac4-atmos", "dee_ac4ajoc_encoder"),
        ("ac4-ims", "dee_ac4ims_encoder"),
    ] {
        ok(&env.deew(&["-i", adm, "-f", format, "-d", "+100ms"]));
        let args = env.run(tool);
        assert_eq!(opt(&args, "-i"), adm, "{format}");
        if format != "ac4-atmos" {
            assert_eq!(opt(&args, "--input-format"), "atmos_mezz", "{format}");
        }
        assert!(
            has(&args, "--start") || has(&args, "--add-silence"),
            "{format}: {args:?}"
        );
        assert!(Path::new(adm).exists() && temp_is_empty(&env), "{format}");
    }
    assert!(env.truehdd_run().is_none());
}

#[test]
fn damf_master_and_its_parts() {
    let env = env_or_skip!();
    let dir = env.work().join("set");
    let atmos = env.damf(&dir, "mix", true);
    let atmos = atmos.to_str().unwrap();
    let out = env.deew(&["-i", atmos, "-f", "ac4-ims", "-ti", "5"]);
    ok(&out);
    assert_eq!(summary_row(&stdout(&out), "Source"), "DAMF Atmos master");
    let args = env.run("dee_ac4ims_encoder");
    assert_eq!(opt(&args, "-i"), atmos);
    assert_eq!(opt(&args, "--input-format"), "atmos_mezz");
    assert!(env.out().join("mix.ac4").exists());
    for part in ["mix.atmos", "mix.atmos.metadata", "mix.atmos.audio"] {
        assert!(dir.join(part).exists(), "{part}");
    }
    // a folder takes the set once, the parts are no inputs
    let out = env.deew(&["-i", dir.to_str().unwrap(), "-f", "ac4-atmos"]);
    ok(&out);
    assert_eq!(summary_row(&stdout(&out), "Files"), "1");
    // the extension is case-insensitive
    let upper = dir.join("LOUD.ATMOS");
    fs::write(&upper, "version: 0.5.1\n").unwrap();
    fs::write(dir.join("LOUD.ATMOS.metadata"), "m").unwrap();
    fs::write(dir.join("LOUD.ATMOS.audio"), "a").unwrap();
    ok(&env.deew(&["-i", upper.to_str().unwrap(), "-f", "ac4-atmos"]));
    // a missing part is an error before anything runs
    let broken = env.damf(&env.work().join("broken"), "b", false);
    let out = env.deew(&["-i", broken.to_str().unwrap(), "-f", "ac4-atmos"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let text = stdout(&out);
    assert!(text.contains("DAMF Atmos master is incomplete"), "{text}");
    assert!(
        text.contains("b.atmos.metadata") && text.contains("b.atmos.audio"),
        "{text}"
    );
}

// ---------------------------------------------------------------------------
// `--probe-json` (hidden, for the GUI)

impl Env {
    /// Run `deew --probe-json <args>`: the JSON of stdout (nothing else may
    /// be there) and the exit code.
    fn probe_json(&self, args: &[&str], envs: &[(&str, &str)]) -> (serde_json::Value, Option<i32>) {
        let mut all = vec!["--probe-json"];
        all.extend_from_slice(args);
        let out = self.deew_with(&all, envs);
        let text = stdout(&out);
        let value: serde_json::Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text:?}"));
        assert!(
            text.ends_with("}\n") && text.matches('\n').count() == 1,
            "{text:?}"
        );
        assert!(
            out.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        (value, out.status.code())
    }
}

#[test]
fn probe_json_of_files_and_tracks() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    env.mka("two.mka", true);
    let config = fs::read(env.config()).unwrap();
    let (json, code) = env.probe_json(&["-i", "in.wav", "two.mka"], &[]);
    assert_eq!(code, Some(0));
    assert_eq!(json["version"], 1);
    assert_eq!(json["error"], serde_json::Value::Null);
    assert_eq!(json["ffprobe"], env.path("bin/ffprobe").to_str().unwrap());
    let files = json["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["path"], "in.wav");
    assert_eq!(files[0]["channels"], 6);
    assert_eq!(files[0]["sampleRate"], 48000);
    assert_eq!(files[0]["bitDepth"], 24);
    assert_eq!(files[0]["codec"], "pcm_s24le");
    assert_eq!(files[0]["atmos"], false);
    assert_eq!(files[0]["master"], false);
    assert_eq!(files[0]["error"], serde_json::Value::Null);
    assert_eq!(files[0]["skipped"], false);
    // no tags: null
    assert_eq!(files[0]["language"], serde_json::Value::Null);
    assert_eq!(files[0]["title"], serde_json::Value::Null);
    // the first audio track of the mka is AC-3
    assert_eq!(files[1]["codec"], "ac3");
    assert_eq!(files[1]["channels"], 6);
    // -ti: the second audio track is the TrueHD one with the Atmos profile
    let (json, code) = env.probe_json(&["-ti", "1", "-i", "two.mka"], &[]);
    assert_eq!(code, Some(0));
    let file = &json["files"][0];
    assert_eq!(
        (file["codec"].as_str(), file["atmos"].as_bool()),
        (Some("truehd"), Some(true))
    );
    assert!(file["channels"].as_i64().is_some_and(|c| c > 0));
    // `s:N`: the stream index of the container
    let (json, _) = env.probe_json(&["-ti", "s:1", "-i", "two.mka"], &[]);
    assert_eq!(json["files"][0]["codec"], "truehd");
    // a track that isn't there is an error of that file, not a skip
    let (json, code) = env.probe_json(&["-ti", "5", "-i", "two.mka"], &[]);
    assert_eq!(code, Some(0));
    assert_eq!(
        json["files"][0]["error"],
        "no audio track 5 (-ti), it has 2 (0-1)"
    );
    assert_eq!(json["files"][0]["skipped"], false);
    assert_eq!(json["files"][0]["channels"], serde_json::Value::Null);
    let (json, _) = env.probe_json(&["-ti", "s:9", "-i", "two.mka"], &[]);
    assert!(
        json["files"][0]["error"]
            .as_str()
            .unwrap()
            .starts_with("no stream 9")
    );
    // other flags are ignored
    let (json, code) = env.probe_json(&["-np", "-f", "ac4", "-b", "999", "-i", "in.wav"], &[]);
    assert_eq!(
        (code, json["files"][0]["channels"].as_i64()),
        (Some(0), Some(6))
    );
    // nothing is created or changed
    assert_eq!(fs::read(env.config()).unwrap(), config);
    assert!(!env.temp().exists());
}

// ---------------------------------------------------------------------------
// Output names: -on, -ot and the config's template

#[test]
fn outputs_must_not_clash() {
    let env = env_or_skip!();
    fs::create_dir_all(env.work().join("a")).unwrap();
    fs::create_dir_all(env.work().join("b")).unwrap();
    for name in ["a/x.wav", "b/X.wav"] {
        let target = env.media("tmp.wav", "5.1", 48000, "pcm_s24le");
        fs::rename(target, env.work().join(name)).unwrap();
    }
    // the same name in two folders, one out folder; compared without case
    let out = env.deew(&["-i", "a/x.wav", "b/X.wav"]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    assert!(
        text.contains("more than one output would be written to the same file"),
        "{text}"
    );
    assert!(text.contains("a/x.wav, b/X.wav"), "{text}");
    assert!(!env.out().join("x.ec3").exists());
    // next to the inputs there is no clash
    ok(&env.deew_with(&["-np", "-oi", "-i", "a/x.wav", "b/X.wav"], &[]));
    assert!(env.work().join("a/x.ec3").exists() && env.work().join("b/X.ec3").exists());
}

#[test]
fn an_output_must_not_be_its_input() {
    let env = env_or_skip!();
    env.media("in.ec3", "5.1", 48000, "eac3");
    let out = env.deew_with(&["-np", "-oi", "-i", "in.ec3"], &[]);
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    assert!(
        text.contains("an output would overwrite its own input file"),
        "{text}"
    );
    assert!(text.contains("in.ec3 (the output of "), "{text}");
    // another name is fine
    ok(&env.deew_with(&["-np", "-oi", "-i", "in.ec3", "-on", "other"], &[]));
    assert!(env.work().join("other.ec3").exists());
}

impl Env {
    /// A Matroska audio file with a 24-bit FLAC track.
    fn flac_mka(&self, name: &str, layout: &str, bits: &str) -> PathBuf {
        let path = self.work().join(name);
        let status = command("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!(
                "anullsrc=channel_layout={layout}:sample_rate=48000"
            ))
            .args(["-t", "2", "-c:a", "flac", "-sample_fmt", bits])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg failed to generate {name}");
        path
    }
}

#[test]
fn auro_in_flac_goes_through_a_wav_pipe_into_harletty() {
    let env = env_or_skip!();
    env.flac_mka("x.mka", "7.1", "s32");
    assert_eq!(
        ffprobe_field(&env.work().join("x.mka"), "bits_per_raw_sample"),
        "24"
    );
    for format in ["ddp-atmos", "thd-atmos", "ac4-atmos", "ac4-ims"] {
        let out = env.deew_env(
            &["-i", "x.mka", "-f", format, "-wm", "loro", "-la"],
            &[("FAKE_SPATIAL", "auro")],
        );
        ok(&out);
        let text = stdout(&out);
        assert!(
            text.contains("-c:a pcm_s24le -f wav - | harletty --codec wav "),
            "{text}"
        );
        let info = env.harletty_run("info").unwrap();
        assert_eq!(
            info,
            ["--codec", "wav", "--loglevel", "off", "info", "--json", "-"]
        );
        let decode = env.harletty_run("decode").unwrap();
        assert_eq!(decode[..2], ["--codec", "wav"]);
        assert_eq!(decode.last().unwrap(), "-");
        assert_eq!(opt(&decode, "--warp-mode"), "loro");
        assert!(has(&decode, "--bed-conform"));
        let bytes: u64 = fs::read_to_string(env.path("bin/harletty.stdin"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(bytes > 1000, "{bytes}");
        assert!(env.truehdd_run().is_none());
        assert!(temp_is_empty(&env), "{format}");
        assert!(
            env.out().join("x.ec3").exists()
                || env.out().join("x.thd").exists()
                || env.out().join("x.ac4").exists()
        );
    }
}

#[test]
fn an_old_config_is_migrated_before_an_encode() {
    let env = env_or_skip!();
    env.media("in.wav", "5.1", 48000, "pcm_s24le");
    let v1 = format!(
        "temp_path = '{}'\nlogo = 0\nmax_instances = 2\npipe = false\n\
         [default_bitrates]\ndd_1_0 = 128\ndd_2_0 = 256\ndd_5_1 = 640\n\
         ddp_1_0 = 128\nddp_2_0 = 256\nddp_5_1 = 768\nac4_2_0 = 256\nac4_5_1 = 448\n\
         ac4_atmos = 448\naac_2_0 = 256\n\
         [summary_sections]\ndeew_info = false\nbinaries = true\ninput_info = true\n\
         output_info = true\nother = true\n",
        env.temp().display()
    );
    fs::write(env.config(), &v1).unwrap();
    let out = env.deew(&["-i", "in.wav"]);
    ok(&out);
    assert!(stdout(&out).contains(
        "config.toml was updated to the new layout, the old one was saved as config_v1.toml"
    ));
    assert_eq!(
        fs::read_to_string(env.path("bin/config_v1.toml")).unwrap(),
        v1
    );
    let new = fs::read_to_string(env.config()).unwrap();
    assert!(new.contains("config_version = 2"), "{new}");
    assert!(new.contains("ddp_5_1 = 768"), "{new}");
    // the migrated values were used: the bitrate, and the encode worked
    assert_eq!(opt(&env.run("dee_ddp_encoder"), "--data-rate"), "768");
    assert!(env.out().join("in.ec3").exists());
}
