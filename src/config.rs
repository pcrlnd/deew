//! Config file handling: locations, generation, display and loading.

use crate::data::{ErrorKind, LOGOS};
use crate::error::{error_line, escape, print_exit};
use crate::rprintln;
use crate::toml_highlight::highlight;
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const CONFIG_TEMPLATE: &str = include_str!("config_template.toml");

/// Top-level keys that have to be present in the config.
pub const CONFIG_KEYS: [&str; 4] = ["config_version", "logo", "summary_sections", "defaults"];

/// `max_instances` is either a number or a string like `'50%'`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum MaxInstances {
    Count(i64),
    Text(String),
}

/// The `pipe` key: `true` and `'auto'` (the default), `'always'`, `false` and
/// `'never'`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PipeMode {
    /// Windows: the temp wav when 2 or more encodes run at once (DEE's named
    /// pipe is much slower then); everywhere else the pipe.
    #[default]
    Auto,
    Always,
    Never,
}

impl PipeMode {
    /// The value of `-p` (like the config's text values).
    pub fn parse(s: &str) -> Option<PipeMode> {
        match s.to_lowercase().as_str() {
            "auto" => Some(PipeMode::Auto),
            "always" => Some(PipeMode::Always),
            "never" => Some(PipeMode::Never),
            _ => None,
        }
    }

    /// Whether the run feeds DEE through the pipe, `parallel` being the number
    /// of encodes that run at the same time.
    pub fn use_pipe(self, windows: bool, parallel: usize) -> bool {
        match self {
            PipeMode::Always => true,
            PipeMode::Never => false,
            PipeMode::Auto => !windows || parallel < 2,
        }
    }
}

impl<'de> Deserialize<'de> for PipeMode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Bool(bool),
            Text(String),
        }
        match Raw::deserialize(deserializer) {
            // configs written since 5.2.0 contain `pipe = true`
            Ok(Raw::Bool(true)) => Ok(PipeMode::Auto),
            Ok(Raw::Bool(false)) => Ok(PipeMode::Never),
            Ok(Raw::Text(text)) => match text.as_str() {
                "auto" => Ok(PipeMode::Auto),
                "always" => Ok(PipeMode::Always),
                "never" => Ok(PipeMode::Never),
                _ => Err(serde::de::Error::custom(format!(
                    "invalid pipe '{text}', expected 'auto', 'always' or false"
                ))),
            },
            Err(_) => Err(serde::de::Error::custom(
                "invalid pipe, expected 'auto', 'always' or false",
            )),
        }
    }
}

/// Defaults of the keys that were added later: configs without them still load.
fn d_7_1_standard() -> i64 {
    1536
}
fn d_7_1_bluray() -> i64 {
    1536
}
fn d_atmos_streaming() -> i64 {
    1024
}
fn d_atmos_standard() -> i64 {
    1536
}
fn d_atmos_bluray() -> i64 {
    1536
}
fn d_ac4_ims() -> i64 {
    256
}

#[derive(Debug, Clone, Deserialize)]
pub struct DefaultBitrates {
    pub dd_1_0: i64,
    pub dd_2_0: i64,
    pub dd_5_1: i64,
    pub ddp_1_0: i64,
    pub ddp_2_0: i64,
    pub ddp_5_1: i64,
    #[serde(default = "d_7_1_standard")]
    pub ddp_7_1_standard: i64,
    #[serde(default = "d_7_1_bluray")]
    pub ddp_7_1_bluray: i64,
    #[serde(default = "d_atmos_streaming")]
    pub ddp_atmos_streaming: i64,
    #[serde(default = "d_atmos_standard")]
    pub ddp_atmos_standard: i64,
    #[serde(default = "d_atmos_bluray")]
    pub ddp_atmos_bluray: i64,
    pub ac4_2_0: i64,
    pub ac4_5_1: i64,
    pub ac4_atmos: i64,
    #[serde(default = "d_ac4_ims")]
    pub ac4_ims: i64,
    pub aac_2_0: i64,
}

/// The profile of 7.1 DDP (`--ddp-mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DdpMode {
    Standard,
    Bluray,
}

impl DdpMode {
    pub fn parse(s: &str) -> Option<DdpMode> {
        match s {
            "standard" => Some(DdpMode::Standard),
            "bluray" => Some(DdpMode::Bluray),
            _ => None,
        }
    }
}

/// The profile of DDP Atmos (`--ddp-atmos-mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DdpAtmosMode {
    Streaming,
    Standard,
    Bluray,
}

impl DdpAtmosMode {
    pub fn parse(s: &str) -> Option<DdpAtmosMode> {
        match s {
            "streaming" => Some(DdpAtmosMode::Streaming),
            "standard" => Some(DdpAtmosMode::Standard),
            "bluray" => Some(DdpAtmosMode::Bluray),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            DdpAtmosMode::Streaming => "streaming",
            DdpAtmosMode::Standard => "standard",
            DdpAtmosMode::Bluray => "bluray",
        }
    }
}

/// The profile of AC4 IMS (`--ac4-ims-mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ac4ImsMode {
    General,
    /// No dialogue enhancement, DRC `music_light` (DEE's music mode).
    Music,
}

impl Ac4ImsMode {
    /// Parse a value case-insensitively.
    pub fn parse(s: &str) -> Option<Ac4ImsMode> {
        match s.to_lowercase().as_str() {
            "general" => Some(Ac4ImsMode::General),
            "music" => Some(Ac4ImsMode::Music),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Ac4ImsMode::General => "general",
            Ac4ImsMode::Music => "music",
        }
    }
}

/// truehdd's warp mode (`-wm`), used when the TrueHD Atmos source has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WarpMode {
    Normal,
    Warping,
    Prologiciix,
    Loro,
}

impl WarpMode {
    /// Parse a value case-insensitively.
    pub fn parse(s: &str) -> Option<WarpMode> {
        match s.to_lowercase().as_str() {
            "normal" => Some(WarpMode::Normal),
            "warping" => Some(WarpMode::Warping),
            "prologiciix" => Some(WarpMode::Prologiciix),
            "loro" => Some(WarpMode::Loro),
            _ => None,
        }
    }

    /// The value of truehdd's `--warp-mode`.
    pub fn name(self) -> &'static str {
        match self {
            WarpMode::Normal => "normal",
            WarpMode::Warping => "warping",
            WarpMode::Prologiciix => "prologiciix",
            WarpMode::Loro => "loro",
        }
    }
}

/// `truehdd_warp_mode`: empty means truehdd's own default (not passed).
fn de_warp_mode<'de, D>(d: D) -> Result<Option<WarpMode>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s = String::deserialize(d)?;
    if s.is_empty() {
        return Ok(None);
    }
    match s.as_str() {
        "normal" => Ok(Some(WarpMode::Normal)),
        "warping" => Ok(Some(WarpMode::Warping)),
        "prologiciix" => Ok(Some(WarpMode::Prologiciix)),
        "loro" => Ok(Some(WarpMode::Loro)),
        _ => Err(serde::de::Error::custom(format!(
            "unknown warp mode `{s}`, expected '', 'normal', 'warping', 'prologiciix' or 'loro'"
        ))),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DefaultModes {
    pub ddp: DdpMode,
    pub ddp_atmos: DdpAtmosMode,
    pub ac4_ims: Ac4ImsMode,
}

fn default_true() -> bool {
    true
}

fn default_ddp_mode() -> DdpMode {
    DdpMode::Standard
}

fn default_atmos_mode() -> DdpAtmosMode {
    DdpAtmosMode::Streaming
}

fn default_ims_mode() -> Ac4ImsMode {
    Ac4ImsMode::General
}

impl Default for DefaultModes {
    fn default() -> Self {
        DefaultModes {
            ddp: default_ddp_mode(),
            ddp_atmos: default_atmos_mode(),
            ac4_ims: default_ims_mode(),
        }
    }
}

/// `output_path`, `output_to_input` and `output_template` of `[defaults]`: where the outputs go.
#[derive(Debug, Clone)]
pub struct OutputConfig {
    /// Empty: the current directory. `-o` overrides it.
    pub path: String,
    /// Write each output next to its input (`-oi`).
    pub to_input: bool,
    /// The name template of the outputs, see `output_name`; a missing or
    /// empty one is `{stem}`. `-ot` and `-on` override it.
    pub template: String,
}

fn default_template() -> String {
    crate::output_name::DEFAULT_TEMPLATE.to_string()
}

impl Default for OutputConfig {
    fn default() -> Self {
        OutputConfig {
            path: String::new(),
            to_input: false,
            template: default_template(),
        }
    }
}

/// `template`: empty is `{stem}`, an invalid template is a config error.
fn de_template<'de, D>(d: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s = String::deserialize(d)?;
    if s.is_empty() {
        return Ok(default_template());
    }
    crate::output_name::Template::parse(&s)
        .map(|_| s)
        .map_err(|e| serde::de::Error::custom(format!("invalid output template: {e}")))
}

/// The names of the encoding summary sections (the program's own order).
pub const SUMMARY_SECTION_NAMES: [&str; 5] = [
    "deew_info",
    "binaries",
    "input_info",
    "output_info",
    "other",
];

/// One section of the encoding summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummarySection {
    DeewInfo,
    Binaries,
    InputInfo,
    OutputInfo,
    Other,
}

impl SummarySection {
    pub fn name(self) -> &'static str {
        match self {
            SummarySection::DeewInfo => "deew_info",
            SummarySection::Binaries => "binaries",
            SummarySection::InputInfo => "input_info",
            SummarySection::OutputInfo => "output_info",
            SummarySection::Other => "other",
        }
    }

    fn parse(name: &str) -> Option<SummarySection> {
        [
            SummarySection::DeewInfo,
            SummarySection::Binaries,
            SummarySection::InputInfo,
            SummarySection::OutputInfo,
            SummarySection::Other,
        ]
        .into_iter()
        .find(|s| s.name() == name)
    }
}

/// The summary sections to show, in the order of the `summary_sections` list.
#[derive(Debug, Clone, Default)]
pub struct SummarySections {
    pub order: Vec<SummarySection>,
}

impl SummarySections {
    /// The `summary_sections` list: the sections to show, in this order.
    fn from_names(names: &[String]) -> Result<SummarySections, String> {
        let mut order = Vec::new();
        for name in names {
            let Some(section) = SummarySection::parse(name) else {
                return Err(format!(
                    "unknown summary section `{name}` in summary_sections, expected {}",
                    SUMMARY_SECTION_NAMES.join(", ")
                ));
            };
            if order.contains(&section) {
                return Err(format!(
                    "summary section `{name}` is listed twice in summary_sections"
                ));
            }
            order.push(section);
        }
        Ok(SummarySections { order })
    }

    pub fn has(&self, section: SummarySection) -> bool {
        self.order.contains(&section)
    }

    /// All sections in the program's own order.
    #[cfg(test)]
    pub fn all() -> SummarySections {
        SummarySections {
            order: SUMMARY_SECTION_NAMES
                .iter()
                .filter_map(|n| SummarySection::parse(n))
                .collect(),
        }
    }
}

/// The config layout this program reads and writes.
pub const CONFIG_VERSION: i64 = 2;

/// The loaded config, flattened from the v2 layout (`[defaults]` etc.).
#[derive(Debug, Clone)]
pub struct Config {
    pub temp_path: String,
    pub max_instances: MaxInstances,
    /// DD/DDP: DEE's 90 degree phase shift of the surround channels.
    pub surround_phase_shift: bool,
    /// DD/DDP: DEE's 120 Hz low-pass filter on the LFE channel.
    pub low_pass_filter: bool,
    /// DD/DDP: 3 dB attenuation of the surround channels.
    pub surround_3db_attenuation: bool,
    /// TrueHD Atmos sources: truehdd's warp mode, `None` (empty) leaves it to truehdd.
    pub truehdd_warp_mode: Option<WarpMode>,
    /// TrueHD Atmos sources: truehdd's bed conformance.
    pub truehdd_bed_conform: bool,
    /// TrueHD Atmos sources: truehdd fills missing time with silence.
    pub truehdd_fill_gaps: bool,
    /// Feed ffmpeg's audio straight into DEE instead of a temp wav.
    pub pipe: PipeMode,
    pub default_bitrates: DefaultBitrates,
    pub summary_sections: SummarySections,
    pub output: OutputConfig,
    pub default_modes: DefaultModes,
}

fn default_max_instances() -> MaxInstances {
    MaxInstances::Text("50%".to_string())
}

/// The top level of the file; `[gui_web]` is for the GUI/web and ignored here.
#[derive(Deserialize)]
struct RawConfig {
    /// Only checked to be a number; the logo is printed from the raw table
    /// before the other keys are validated.
    #[allow(dead_code)]
    logo: i64,
    summary_sections: Vec<String>,
    defaults: RawDefaults,
}

#[derive(Deserialize)]
struct RawDefaults {
    #[serde(default)]
    temp_path: String,
    #[serde(default = "default_max_instances")]
    max_instances: MaxInstances,
    #[serde(default)]
    pipe: PipeMode,
    #[serde(default)]
    output_path: String,
    #[serde(default)]
    output_to_input: bool,
    #[serde(default = "default_template", deserialize_with = "de_template")]
    output_template: String,
    #[serde(default = "default_ddp_mode")]
    ddp_mode: DdpMode,
    #[serde(default = "default_atmos_mode")]
    ddp_atmos_mode: DdpAtmosMode,
    #[serde(default = "default_ims_mode")]
    ac4_ims_mode: Ac4ImsMode,
    #[serde(default = "default_true")]
    surround_phase_shift: bool,
    #[serde(default)]
    surround_3db_attenuation: bool,
    #[serde(default = "default_true")]
    low_pass_filter: bool,
    #[serde(default, deserialize_with = "de_warp_mode")]
    truehdd_warp_mode: Option<WarpMode>,
    #[serde(default)]
    truehdd_bed_conform: bool,
    #[serde(default = "default_true")]
    truehdd_fill_gaps: bool,
    bitrates: DefaultBitrates,
}

/// The keys of `[defaults.bitrates]`.
pub const BITRATE_KEYS: [&str; 16] = [
    "dd_1_0",
    "dd_2_0",
    "dd_5_1",
    "ddp_1_0",
    "ddp_2_0",
    "ddp_5_1",
    "ddp_7_1_standard",
    "ddp_7_1_bluray",
    "ddp_atmos_streaming",
    "ddp_atmos_standard",
    "ddp_atmos_bluray",
    "ac4_2_0",
    "ac4_5_1",
    "ac4_atmos",
    "ac4_ims",
    "aac_2_0",
];

/// `config_version`, when present, has to be 2.
fn check_version(table: &toml::Table) -> Result<(), String> {
    match table.get("config_version") {
        None => Ok(()),
        Some(toml::Value::Integer(CONFIG_VERSION)) => Ok(()),
        Some(toml::Value::Integer(n)) => Err(format!("unsupported config_version {n}")),
        Some(other) => Err(format!("unsupported config_version {other}")),
    }
}

impl Config {
    /// Read a v2 config table.
    pub fn from_table(table: toml::Table) -> Result<Config, String> {
        check_version(&table)?;
        if let Some(toml::Value::Table(bitrates)) = table
            .get("defaults")
            .and_then(|d| d.as_table())
            .and_then(|d| d.get("bitrates"))
        {
            for key in bitrates.keys() {
                if !BITRATE_KEYS.contains(&key.as_str()) {
                    return Err(format!(
                        "`{key}` is in [defaults.bitrates], but it is not a bitrate \
                         (a key put at the end of the file belongs to the last [section]: \
                         move it to [defaults])"
                    ));
                }
            }
        }
        let raw: RawConfig = table
            .try_into()
            .map_err(|e: toml::de::Error| e.message().to_string())?;
        let d = raw.defaults;
        Ok(Config {
            temp_path: d.temp_path,
            max_instances: d.max_instances,
            surround_phase_shift: d.surround_phase_shift,
            low_pass_filter: d.low_pass_filter,
            surround_3db_attenuation: d.surround_3db_attenuation,
            truehdd_warp_mode: d.truehdd_warp_mode,
            truehdd_bed_conform: d.truehdd_bed_conform,
            truehdd_fill_gaps: d.truehdd_fill_gaps,
            pipe: d.pipe,
            default_bitrates: d.bitrates,
            summary_sections: SummarySections::from_names(&raw.summary_sections)?,
            output: OutputConfig {
                path: d.output_path,
                to_input: d.output_to_input,
                template: d.output_template,
            },
            default_modes: DefaultModes {
                ddp: d.ddp_mode,
                ddp_atmos: d.ddp_atmos_mode,
                ac4_ims: d.ac4_ims_mode,
            },
        })
    }

    /// Read a v2 config from its text.
    pub fn parse(text: &str) -> Result<Config, String> {
        let table = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
        Config::from_table(table)
    }
}

#[derive(Debug, Clone)]
pub struct Paths {
    /// The only config location: `config.toml` next to the executable.
    pub config: PathBuf,
    pub exe_dir: PathBuf,
}

impl Paths {
    /// Paths of the standalone build, based on the running executable.
    pub fn resolve() -> Paths {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        Paths {
            config: exe_dir.join("config.toml"),
            exe_dir,
        }
    }
}

/// `-c`: show the config location and the current config.
pub fn show_config(paths: &Paths) -> ! {
    rprintln!(
        "[bold cyan]Your config location:[/bold cyan]\n{}\n\n[bold cyan]Your current config:[/bold cyan]",
        escape(&paths.config.display().to_string())
    );
    if !paths.config.exists() {
        rprintln!("You don't have a config currently.");
        std::process::exit(0);
    }
    match std::fs::read_to_string(&paths.config) {
        Ok(content) => rprintln!("{}", highlight(&content)),
        Err(e) => error_line(&escape(&format!(
            "failed to read {}: {e}",
            paths.config.display()
        ))),
    }
    std::process::exit(0);
}

/// `-gc`: [`generate_config`], but an existing config is only overwritten
/// after a y/n question (declining exits with 1, like the other questions);
/// with `-np` it is overwritten and the question is printed as a note.
pub fn generate_config_asking(paths: &Paths, no_prompt: bool) -> ! {
    if paths.config.exists() {
        let shown = escape(&paths.config.display().to_string());
        let question =
            format!("config.toml already exists at {shown}, overwrite it with the defaults?");
        if no_prompt {
            crate::events::warning(&crate::markup::strip(&question));
            rprintln!(
                "[bold yellow]{question}[/bold yellow] [not bold white]Overwriting it (-np).[/not bold white]"
            );
        } else if !crate::prompt::confirm(&question) {
            std::process::exit(1);
        }
    }
    generate_config(paths, 0)
}

/// Write the template next to the executable and exit with `exit_code`:
/// 0 for an explicit `-gc` (it did what was asked), 1 when the config was
/// auto-created because it was missing (the requested run did not happen).
/// A failed write always exits 1 via `error_line`.
pub fn generate_config(paths: &Paths, exit_code: i32) -> ! {
    let target = &paths.config;
    if let Err(e) = std::fs::write(target, CONFIG_TEMPLATE) {
        error_line(&escape(&format!(
            "failed to write {}: {e}",
            target.display()
        )));
    }
    println!();
    rprintln!("{}", highlight(CONFIG_TEMPLATE));
    rprintln!(
        "\n[bold cyan]The above config has been created at:[/bold cyan]\n{}",
        escape(&target.display().to_string())
    );
    std::process::exit(exit_code);
}

fn read_table(path: &Path) -> Result<toml::Table, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    text.parse::<toml::Table>().map_err(|e| e.to_string())
}

/// The default bitrates and modes for `-lb`: the config's values, the program
/// defaults (the template's) for what is missing or when there is no usable config.
/// An old (v1) config is read through the migration, the file is not changed.
pub fn default_values(paths: &Paths) -> (DefaultBitrates, DefaultModes) {
    let table = std::fs::read_to_string(&paths.config)
        .ok()
        .and_then(|text| {
            let table = text.parse::<toml::Table>().ok()?;
            if table.contains_key("config_version") {
                return Some(table);
            }
            crate::config_migrate::migrate_v1_to_v2(&text)
                .ok()?
                .parse::<toml::Table>()
                .ok()
        });
    default_values_of(table)
}

pub fn default_values_of(user: Option<toml::Table>) -> (DefaultBitrates, DefaultModes) {
    let template: toml::Table = CONFIG_TEMPLATE.parse().expect("template parses");
    let fallback = Config::from_table(template.clone()).expect("template is a valid config");
    let Some(user) = user else {
        return (fallback.default_bitrates, fallback.default_modes);
    };
    let mut merged = template;
    if let (Some(toml::Value::Table(base)), Some(toml::Value::Table(over))) =
        (merged.get_mut("defaults"), user.get("defaults"))
    {
        for (k, v) in over {
            match (base.get_mut(k), v) {
                (Some(toml::Value::Table(b)), toml::Value::Table(o)) => {
                    for (k, v) in o {
                        b.insert(k.clone(), v.clone());
                    }
                }
                _ => {
                    base.insert(k.clone(), v.clone());
                }
            }
        }
    }
    match Config::from_table(merged) {
        Ok(c) => (c.default_bitrates, c.default_modes),
        Err(_) => (fallback.default_bitrates, fallback.default_modes),
    }
}

/// Load the raw config table from the config file.
fn load_table(paths: &Paths) -> Result<(PathBuf, toml::Table), String> {
    let path = &paths.config;
    match read_table(path) {
        Ok(table) => Ok((path.clone(), table)),
        Err(e) => Err(format!("{}:\n{}", path.display(), e.trim_end())),
    }
}

/// Missing top-level keys, in config order.
pub fn missing_keys(table: &toml::Table) -> Vec<&'static str> {
    CONFIG_KEYS
        .into_iter()
        .filter(|k| !table.contains_key(*k))
        .collect()
}

/// `--migrate-config`: bring an old config to the current layout.
pub fn migrate_command(paths: &Paths) -> ! {
    if !paths.config.exists() {
        rprintln!("There is no config.toml, nothing to migrate.");
        std::process::exit(0);
    }
    match crate::config_migrate::migrate_file(&paths.config) {
        Ok(Some(backup)) => {
            rprintln!("{}", migrated_notice(&backup));
            std::process::exit(0);
        }
        Ok(None) => {
            rprintln!("config.toml is already up to date.");
            std::process::exit(0);
        }
        Err(e) => error_line(&escape(&e)),
    }
}

fn migrated_notice(backup: &Path) -> String {
    format!(
        "[bold yellow]config.toml[/bold yellow] [not bold white]was updated to the new layout, the old one was saved as {}[/not bold white]",
        escape(
            &backup
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        )
    )
}

/// Load the config (printing the logo), exiting with an error message if it
/// is unusable. Generates a config first if none exists, and migrates an old
/// (v1) one.
pub fn load(paths: &Paths) -> Config {
    if !paths.config.exists() {
        rprintln!(
            "[bold yellow]config.toml[/bold yellow] [not bold white]is missing, creating one...[/not bold white]"
        );
        generate_config(paths, 1);
    }

    let (path, mut table) = match load_table(paths) {
        Ok(loaded) => loaded,
        Err(e) => error_line(&escape(&format!("failed to parse config.toml: {e}"))),
    };

    if !table.contains_key("config_version") {
        match crate::config_migrate::migrate_file(&paths.config) {
            Ok(Some(backup)) => rprintln!("{}", migrated_notice(&backup)),
            Ok(None) => {}
            Err(e) => error_line(&escape(&e)),
        }
        table = match load_table(paths) {
            Ok((_, table)) => table,
            Err(e) => error_line(&escape(&format!("failed to parse config.toml: {e}"))),
        };
    }

    if let Some(logo) = table.get("logo").and_then(|v| v.as_integer())
        && 0 < logo
        && logo <= LOGOS.len() as i64
    {
        rprintln!("{}", LOGOS[(logo - 1) as usize]);
    }

    if let Err(e) = check_version(&table) {
        error_line(&escape(&format!("invalid config {}: {e}", path.display())));
    }

    let missing = missing_keys(&table);
    if !missing.is_empty() {
        print_exit(
            ErrorKind::ConfigKey,
            Some(&format!(
                "[bold yellow]{}[/bold yellow]",
                missing.join("[not bold white], [/not bold white]")
            )),
        );
    }

    match Config::from_table(table) {
        Ok(config) => config,
        Err(e) => error_line(&escape(&format!(
            "invalid config {}: {}",
            path.display(),
            e
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Config {
        Config::parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    fn parse_err(text: &str) -> String {
        Config::parse(text).unwrap_err()
    }

    #[test]
    fn template_deserializes() {
        let config = parse(CONFIG_TEMPLATE);
        assert_eq!(config.temp_path, "");
        assert_eq!(config.max_instances, MaxInstances::Text("50%".into()));
        assert_eq!(config.default_bitrates.ddp_5_1, 1024);
        let d = &config.default_bitrates;
        assert_eq!((d.ac4_2_0, d.ac4_5_1, d.ac4_atmos), (256, 448, 448));
        assert_eq!(d.ac4_ims, 256);
        assert_eq!((d.ddp_atmos_streaming, d.aac_2_0), (1024, 256));
        assert_eq!((d.ddp_7_1_standard, d.ddp_atmos_bluray), (1536, 1536));
        assert_eq!(config.output.path, "");
        assert!(!config.output.to_input);
        assert_eq!(config.output.template, "{stem}");
        assert_eq!(config.default_modes.ddp, DdpMode::Standard);
        assert_eq!(config.default_modes.ddp_atmos, DdpAtmosMode::Streaming);
        let s = &config.summary_sections;
        assert_eq!(
            s.order,
            [
                SummarySection::InputInfo,
                SummarySection::OutputInfo,
                SummarySection::Other
            ]
        );
        assert!(CONFIG_TEMPLATE.contains("config_version = 2"));
    }

    #[test]
    fn gui_web_section_is_ignored() {
        assert!(CONFIG_TEMPLATE.contains("[gui_web]"));
        assert!(CONFIG_TEMPLATE.contains("[gui_web.web_users]"));
        let without = CONFIG_TEMPLATE.split("[gui_web]").next().unwrap();
        parse(without);
        let users = format!("{CONFIG_TEMPLATE}\nbob = 'hash'\n");
        parse(&users);
    }

    #[test]
    fn summary_sections_is_a_list() {
        let with =
            |list: &str| CONFIG_TEMPLATE.replace("['input_info', 'output_info', 'other']", list);
        let s = parse(&with("['other', 'deew_info']")).summary_sections;
        assert_eq!(s.order, [SummarySection::Other, SummarySection::DeewInfo]);
        let s = parse(&with("[]")).summary_sections;
        assert!(s.order.is_empty());
        let s = parse(&with(
            "['deew_info','binaries','input_info','output_info','other']",
        ))
        .summary_sections;
        assert_eq!(s.order, SummarySections::all().order);
        let e = parse_err(&with("['input_info', 'nope']"));
        assert!(e.contains("nope"), "{e}");
        let e = parse_err(&with("['other', 'input_info', 'other']"));
        assert!(e.contains("`other`") && e.contains("twice"), "{e}");
        assert!(Config::parse(&with("'other'")).is_err());
    }

    #[test]
    fn config_version_has_to_be_2() {
        let e = parse_err(&CONFIG_TEMPLATE.replace("config_version = 2", "config_version = 3"));
        assert_eq!(e, "unsupported config_version 3");
        let e = parse_err(&CONFIG_TEMPLATE.replace("config_version = 2", "config_version = 1"));
        assert_eq!(e, "unsupported config_version 1");
    }

    #[test]
    fn unknown_bitrate_key_is_named() {
        let t = format!("{CONFIG_TEMPLATE}\n    [defaults.bitrates]\n");
        assert!(Config::parse(&t).is_err()); // duplicate table
        let t = CONFIG_TEMPLATE.replace(
            "    aac_2_0 = 256\n",
            "    aac_2_0 = 256\n    ddp_mode = 'bluray'\n",
        );
        let e = parse_err(&t);
        assert!(
            e.contains("ddp_mode") && e.contains("[defaults.bitrates]"),
            "{e}"
        );
    }

    #[test]
    fn max_instances_number() {
        let t = CONFIG_TEMPLATE.replace("max_instances = '50%'", "max_instances = 4");
        assert_eq!(parse(&t).max_instances, MaxInstances::Count(4));
    }

    #[test]
    fn missing_bitrate_is_an_error() {
        for key in ["ac4_atmos", "ddp_5_1", "aac_2_0", "ac4_5_1"] {
            let t: String = CONFIG_TEMPLATE
                .lines()
                .filter(|l| !l.trim_start().starts_with(&format!("{key} =")))
                .map(|l| format!("{l}\n"))
                .collect();
            let e = parse_err(&t);
            assert!(e.contains(key), "{e}");
        }
    }

    #[test]
    fn ac4_ims_bitrate_is_optional() {
        assert!(CONFIG_TEMPLATE.contains("\n    ac4_ims = 256\n"));
        let without = CONFIG_TEMPLATE.replace("    ac4_ims = 256\n", "");
        assert_eq!(parse(&without).default_bitrates.ac4_ims, 256);
        let set = CONFIG_TEMPLATE.replace("ac4_ims = 256", "ac4_ims = 96");
        assert_eq!(parse(&set).default_bitrates.ac4_ims, 96);
    }

    #[test]
    fn old_tool_keys_are_ignored() {
        let old = format!("dee_path = '/x'\nffmpeg_path = 'C:/ffmpeg.exe'\n{CONFIG_TEMPLATE}");
        parse(&old);
    }

    #[test]
    fn missing_defaults_use_the_program_defaults() {
        let min = "config_version = 2\nlogo = 1\nsummary_sections = []\n\
            [defaults.bitrates]\ndd_1_0 = 128\ndd_2_0 = 256\ndd_5_1 = 640\nddp_1_0 = 128\n\
            ddp_2_0 = 256\nddp_5_1 = 1024\nac4_2_0 = 256\n\
            ac4_5_1 = 448\nac4_atmos = 448\naac_2_0 = 256\n";
        let config = parse(min);
        assert_eq!(config.default_bitrates.ddp_atmos_streaming, 1024);
        assert_eq!(config.default_bitrates.ddp_7_1_standard, 1536);
        assert_eq!(config.default_bitrates.ac4_ims, 256);
        assert_eq!(config.default_modes.ddp_atmos, DdpAtmosMode::Streaming);
        assert!(config.output.path.is_empty());
        assert!(config.surround_phase_shift && config.low_pass_filter);
        assert_eq!(config.pipe, PipeMode::Auto);
        assert_eq!(config.output.template, "{stem}");
    }

    #[test]
    fn surround_phase_shift_defaults_to_true() {
        assert!(parse(CONFIG_TEMPLATE).surround_phase_shift);
        assert!(CONFIG_TEMPLATE.contains("\n    surround_phase_shift = true"));
        // not required: configs without the key still load
        assert!(!CONFIG_KEYS.contains(&"surround_phase_shift"));
        let without = CONFIG_TEMPLATE.replace("surround_phase_shift = true", "");
        assert!(parse(&without).surround_phase_shift);
        let off = CONFIG_TEMPLATE.replace(
            "surround_phase_shift = true",
            "surround_phase_shift = false",
        );
        assert!(!parse(&off).surround_phase_shift);
        let bad =
            CONFIG_TEMPLATE.replace("surround_phase_shift = true", "surround_phase_shift = 3");
        assert!(Config::parse(&bad).is_err());
    }

    #[test]
    fn low_pass_filter_and_3db_defaults() {
        let config = parse(CONFIG_TEMPLATE);
        assert!(config.low_pass_filter);
        assert!(!config.surround_3db_attenuation);
        assert!(!CONFIG_KEYS.contains(&"low_pass_filter"));
        assert!(!CONFIG_KEYS.contains(&"surround_3db_attenuation"));
        let without = CONFIG_TEMPLATE
            .replace("low_pass_filter = true", "")
            .replace("surround_3db_attenuation = false", "");
        let old = parse(&without);
        assert!(old.low_pass_filter && !old.surround_3db_attenuation);
        let set = CONFIG_TEMPLATE
            .replace("low_pass_filter = true", "low_pass_filter = false")
            .replace(
                "surround_3db_attenuation = false",
                "surround_3db_attenuation = true",
            );
        let on = parse(&set);
        assert!(!on.low_pass_filter && on.surround_3db_attenuation);
        let bad = CONFIG_TEMPLATE.replace("low_pass_filter = true", "low_pass_filter = 3");
        assert!(Config::parse(&bad).is_err());
        let bad = CONFIG_TEMPLATE.replace(
            "surround_3db_attenuation = false",
            "surround_3db_attenuation = 'x'",
        );
        assert!(Config::parse(&bad).is_err());
    }

    #[test]
    fn truehdd_options_defaults_and_errors() {
        let config = parse(CONFIG_TEMPLATE);
        assert_eq!(config.truehdd_warp_mode, None);
        assert!(!config.truehdd_bed_conform);
        assert!(config.truehdd_fill_gaps);
        assert!(CONFIG_TEMPLATE.contains("\n    truehdd_fill_gaps = true"));
        assert!(!CONFIG_KEYS.contains(&"truehdd_fill_gaps"));
        assert!(CONFIG_TEMPLATE.contains("\n    truehdd_warp_mode = ''"));
        assert!(CONFIG_TEMPLATE.contains("\n    truehdd_bed_conform = false"));
        assert!(!CONFIG_KEYS.contains(&"truehdd_warp_mode"));
        assert!(!CONFIG_KEYS.contains(&"truehdd_bed_conform"));
        let without = CONFIG_TEMPLATE
            .replace("truehdd_warp_mode = ''", "")
            .replace("truehdd_bed_conform = false", "")
            .replace("truehdd_fill_gaps = true", "");
        let old = parse(&without);
        assert_eq!(old.truehdd_warp_mode, None);
        assert!(!old.truehdd_bed_conform);
        assert!(old.truehdd_fill_gaps);
        let off = parse(
            &CONFIG_TEMPLATE.replace("truehdd_fill_gaps = true", "truehdd_fill_gaps = false"),
        );
        assert!(!off.truehdd_fill_gaps);
        let bad = CONFIG_TEMPLATE.replace("truehdd_fill_gaps = true", "truehdd_fill_gaps = 'x'");
        assert!(Config::parse(&bad).is_err());
        for (text, want) in [
            ("normal", WarpMode::Normal),
            ("warping", WarpMode::Warping),
            ("prologiciix", WarpMode::Prologiciix),
            ("loro", WarpMode::Loro),
        ] {
            let set = CONFIG_TEMPLATE
                .replace(
                    "truehdd_warp_mode = ''",
                    &format!("truehdd_warp_mode = '{text}'"),
                )
                .replace("truehdd_bed_conform = false", "truehdd_bed_conform = true");
            let c = parse(&set);
            assert_eq!(c.truehdd_warp_mode, Some(want));
            assert!(c.truehdd_bed_conform);
            assert_eq!(want.name(), text);
        }
        let bad = CONFIG_TEMPLATE.replace("truehdd_warp_mode = ''", "truehdd_warp_mode = 'x'");
        assert!(Config::parse(&bad).is_err());
        let bad = CONFIG_TEMPLATE.replace("truehdd_warp_mode = ''", "truehdd_warp_mode = 3");
        assert!(Config::parse(&bad).is_err());
        let bad =
            CONFIG_TEMPLATE.replace("truehdd_bed_conform = false", "truehdd_bed_conform = 'x'");
        assert!(Config::parse(&bad).is_err());
    }

    #[test]
    fn pipe_modes() {
        assert_eq!(parse(CONFIG_TEMPLATE).pipe, PipeMode::Auto);
        assert!(CONFIG_TEMPLATE.contains("\n    pipe = 'auto'"));
        assert!(!CONFIG_KEYS.contains(&"pipe"));
        let with = |value: &str| {
            Config::parse(&CONFIG_TEMPLATE.replace("pipe = 'auto'", &format!("pipe = {value}")))
        };
        let without = CONFIG_TEMPLATE.replace("pipe = 'auto'", "");
        assert_eq!(parse(&without).pipe, PipeMode::Auto);
        assert_eq!(with("true").unwrap().pipe, PipeMode::Auto);
        assert_eq!(with("false").unwrap().pipe, PipeMode::Never);
        assert_eq!(with("'auto'").unwrap().pipe, PipeMode::Auto);
        assert_eq!(with("'always'").unwrap().pipe, PipeMode::Always);
        assert_eq!(with("'never'").unwrap().pipe, PipeMode::Never);
        let e = with("'sometimes'").unwrap_err();
        assert!(e.contains("sometimes"), "{e}");
        assert!(with("3").is_err());
        assert!(with("'AUTO'").is_err());
    }

    #[test]
    fn pipe_decision() {
        for parallel in [1, 2, 8] {
            for windows in [false, true] {
                assert!(PipeMode::Always.use_pipe(windows, parallel));
                assert!(!PipeMode::Never.use_pipe(windows, parallel));
            }
            assert!(PipeMode::Auto.use_pipe(false, parallel));
        }
        assert!(PipeMode::Auto.use_pipe(true, 0));
        assert!(PipeMode::Auto.use_pipe(true, 1));
        assert!(!PipeMode::Auto.use_pipe(true, 2));
        assert!(!PipeMode::Auto.use_pipe(true, 4));
    }

    #[test]
    fn invalid_mode_is_an_error() {
        let t = CONFIG_TEMPLATE.replace("ddp_mode = 'standard'", "ddp_mode = 'nope'");
        let e = parse_err(&t);
        assert!(e.contains("nope"), "{e}");
        let t = CONFIG_TEMPLATE.replace("ddp_atmos_mode = 'streaming'", "ddp_atmos_mode = 'x'");
        assert!(Config::parse(&t).is_err());
        let t = CONFIG_TEMPLATE.replace("ac4_ims_mode = 'general'", "ac4_ims_mode = 'x'");
        let e = parse_err(&t);
        assert!(e.contains("x"), "{e}");
        let t = CONFIG_TEMPLATE.replace("ac4_ims_mode = 'general'", "ac4_ims_mode = 'Music'");
        assert!(Config::parse(&t).is_err());
    }

    #[test]
    fn invalid_output_template_is_an_error() {
        let t = CONFIG_TEMPLATE.replace("output_template = '{stem}'", "output_template = '{nope}'");
        assert!(parse_err(&t).contains("invalid output template"));
        let t = CONFIG_TEMPLATE.replace("output_template = '{stem}'", "output_template = ''");
        assert_eq!(parse(&t).output.template, "{stem}");
    }

    #[test]
    fn ac4_ims_mode_is_optional_in_the_config() {
        assert!(CONFIG_TEMPLATE.contains("\n    ac4_ims_mode = 'general'"));
        assert_eq!(
            parse(CONFIG_TEMPLATE).default_modes.ac4_ims,
            Ac4ImsMode::General
        );
        let without = CONFIG_TEMPLATE.replace("ac4_ims_mode = 'general'", "");
        assert_eq!(parse(&without).default_modes.ac4_ims, Ac4ImsMode::General);
        let music = CONFIG_TEMPLATE.replace("ac4_ims_mode = 'general'", "ac4_ims_mode = 'music'");
        assert_eq!(parse(&music).default_modes.ac4_ims, Ac4ImsMode::Music);
    }

    #[test]
    fn default_values_merge_the_user_defaults() {
        let user: toml::Table =
            "[defaults]\nddp_mode = 'bluray'\n[defaults.bitrates]\ndd_1_0 = 99\n"
                .parse()
                .unwrap();
        let (b, m) = default_values_of(Some(user));
        assert_eq!(b.dd_1_0, 99);
        assert_eq!(b.dd_2_0, 256);
        assert_eq!(m.ddp, DdpMode::Bluray);
        let (b, m) = default_values_of(None);
        assert_eq!((b.dd_1_0, m.ddp), (128, DdpMode::Standard));
    }

    #[test]
    fn finds_missing_keys() {
        let table: toml::Table = "logo = 1\nconfig_version = 2\n".parse().unwrap();
        assert_eq!(missing_keys(&table), ["summary_sections", "defaults"]);
        let full: toml::Table = CONFIG_TEMPLATE.parse().unwrap();
        assert!(missing_keys(&full).is_empty());
    }
}
