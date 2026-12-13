//! What the GUI shows of the input files comes from the deew CLI itself
//! (`deew --probe-json`, see `cli::probe_inputs`), so it always matches what
//! deew will do. This module has the types of that answer, its parsing, and
//! the config reading of the GUI.

use serde::Deserialize;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The `version` of the JSON of `deew --probe-json` that is understood.
pub const PROBE_JSON_VERSION: u64 = 1;

/// Result for one input file. Either the properties or `error`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileProbe {
    pub path: String,
    pub channels: Option<i64>,
    pub sample_rate: Option<i64>,
    /// Raw bit depth, before the CLI's normalisation to 16/24/32.
    pub bit_depth: Option<i64>,
    /// ffprobe's `codec_name` of the stream (e.g. `truehd`), or the label of
    /// an Atmos master.
    pub codec: Option<String>,
    /// ffprobe's stream `profile` mentions Dolby Atmos.
    pub atmos: bool,
    /// The `language` tag of the selected track, `None` when missing (also
    /// from a deew that doesn't report it).
    #[serde(default)]
    pub language: Option<String>,
    /// The `title` tag of the selected track.
    #[serde(default)]
    pub title: Option<String>,
    /// An Atmos master (ADM BWF / DAMF) that DEE reads directly: `codec` is
    /// its label, never probed with ffprobe.
    pub master: bool,
    pub error: Option<String>,
    /// A file of a folder that isn't audio: left out, not an error.
    pub skipped: bool,
    /// A DTS:X track; `channels` are those of the bed. False from a deew that
    /// doesn't report it.
    #[serde(default)]
    pub dtsx: bool,
    /// An Auro-3D track: its layout and the channel layout that carries it.
    /// `None` when it isn't Auro-3D or from a deew that doesn't report it.
    #[serde(default)]
    pub auro: Option<Auro>,
}

/// Auro-3D details of a track, e.g. layout `13.1` carried in `7.1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Auro {
    #[serde(default)]
    pub layout: Option<String>,
    #[serde(default)]
    pub carrier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    /// The resolved ffprobe executable.
    pub ffprobe: String,
    pub files: Vec<FileProbe>,
}

/// The raw answer of `deew --probe-json`.
#[derive(Debug, Deserialize)]
struct CliProbe {
    version: Option<u64>,
    ffprobe: Option<String>,
    #[serde(default)]
    files: Vec<FileProbe>,
    error: Option<String>,
}

const TOO_OLD: &str = "this deew is too old for this deew-gui, update deew";

/// Reads the stdout of `deew --probe-json`. An output that isn't that JSON
/// (an older deew prints its usage for the unknown flag), or of an unknown
/// version, means the deew is too old; the `error` of the answer is an error.
pub fn parse_probe_json(stdout: &str) -> Result<ProbeResult, String> {
    let probe: CliProbe = serde_json::from_str(stdout.trim()).map_err(|_| TOO_OLD.to_string())?;
    if probe.version != Some(PROBE_JSON_VERSION) {
        return Err(TOO_OLD.to_string());
    }
    if let Some(error) = probe.error {
        return Err(error);
    }
    Ok(ProbeResult {
        ffprobe: probe.ffprobe.unwrap_or_default(),
        files: probe.files,
    })
}

/// The only config location, like the CLI: `config.toml` next to the CLI
/// executable. `None` without a CLI.
pub fn config_path(cli_dir: Option<&Path>) -> Option<PathBuf> {
    cli_dir.map(|dir| dir.join("config.toml"))
}

/// The `[defaults.bitrates]` table of a config text (v1: `[default_bitrates]`,
/// when it has no `config_version = 2`) as key -> kbps. Empty if the text is
/// not TOML or has no such table; non-integer values are skipped.
pub fn parse_default_bitrates(text: &str) -> BTreeMap<String, i64> {
    let table = text.parse::<toml::Table>().ok();
    let v2 = table.as_ref().is_some_and(|t| {
        t.get("config_version")
            .and_then(toml::Value::as_integer)
            .is_some_and(|v| v >= 2)
    });
    table
        .and_then(|table| {
            let found = if v2 {
                table.get("defaults")?.get("bitrates")
            } else {
                table.get("default_bitrates")
            };
            match found {
                Some(toml::Value::Table(t)) => Some(t.clone()),
                _ => None,
            }
        })
        .map(|t| {
            t.into_iter()
                .filter_map(|(key, value)| value.as_integer().map(|n| (key, n)))
                .collect()
        })
        .unwrap_or_default()
}

/// The default bitrates of the config file (empty when there is none).
pub fn default_bitrates(config: Option<&Path>) -> BTreeMap<String, i64> {
    config
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| parse_default_bitrates(&text))
        .unwrap_or_default()
}
