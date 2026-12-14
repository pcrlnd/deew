//! GUI settings, stored in the deew `config.toml` (layout v2,
//! `config_version = 2`): `gui_web.progress`, `.scaling`, `.use_system_font`,
//! `.show_advanced_options`, `.window_size`, `.theme`, `.minimum_output_height`, `.title_bar` (the CLI ignores the
//! `[gui_web]` section) and the CLI's `defaults.output_path` /
//! `defaults.output_to_input`. Saving edits only `gui_web.progress`,
//! `gui_web.show_advanced_options` and the two
//! `defaults` output keys (the other `gui_web` keys are only written when a new
//! `[gui_web]` section is added); `save_theme` edits only `gui_web.theme` and
//! `save_window_size` only `gui_web.window_size`. All keep the rest of the file
//! (comments, quoting, indentation) as it is; every save also adds
//! `gui_web.show_advanced_options = false` when that key is missing.
//!
//! A config without `config_version = 2` is read from the old v1 places
//! (`[gui]`, `[output]`, `[default_modes]`, top-level keys) and never written:
//! saving returns `OLD_LAYOUT`.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use toml_edit::{DocumentMut, Item, Table, Value};

/// What the output area of the GUI shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProgressView {
    /// The terminal output of the CLI.
    #[default]
    Cli,
    /// Progress bars, warnings and pop-up prompts in the window.
    Native,
}

impl ProgressView {
    fn as_str(self) -> &'static str {
        match self {
            ProgressView::Cli => "cli",
            ProgressView::Native => "native",
        }
    }

    fn from_str(value: &str) -> Option<ProgressView> {
        match value {
            "cli" => Some(ProgressView::Cli),
            "native" => Some(ProgressView::Native),
            _ => None,
        }
    }
}

/// `gui_web.title_bar`: the window frame of deew-gui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TitleBar {
    /// deew-gui draws its own title bar.
    #[default]
    Custom,
    /// The operating system's window border.
    Native,
}

impl TitleBar {
    fn from_str(value: &str) -> Option<TitleBar> {
        match value {
            "custom" => Some(TitleBar::Custom),
            "native" => Some(TitleBar::Native),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            TitleBar::Custom => "custom",
            TitleBar::Native => "native",
        }
    }
}

/// `gui_web.theme`: the colour theme of deew-gui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Follows the operating system.
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    fn as_str(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    fn from_str(value: &str) -> Option<ThemeMode> {
        match value {
            "system" => Some(ThemeMode::System),
            "light" => Some(ThemeMode::Light),
            "dark" => Some(ThemeMode::Dark),
            _ => None,
        }
    }
}

/// `gui_web.window_size`: the inner size of the deew-gui window in logical
/// pixels, written `'1100x900'`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSize {
    pub width: u32,
    pub height: u32,
}

impl Default for WindowSize {
    fn default() -> Self {
        WindowSize {
            width: 1100,
            height: 900,
        }
    }
}

impl WindowSize {
    fn as_text(self) -> String {
        format!("{}x{}", self.width, self.height)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiSettings {
    pub progress: ProgressView,
    /// `gui_web.show_advanced_options`: show the options that only the CLI's
    /// full help (`-fh`) lists.
    #[serde(default)]
    pub show_advanced_options: bool,
    /// `defaults.output_path`: the output directory (`-o`), empty uses the default.
    #[serde(default)]
    pub output: String,
    /// `defaults.output_to_input`: save each output next to its input (`-oi`).
    #[serde(default)]
    pub to_input: bool,
    /// `gui_web.scaling`: zoom of the deew-gui window in percent (80 to 150).
    /// Read-only for the GUI: saving keeps the value in the file.
    #[serde(default = "default_scaling")]
    pub scaling: u16,
    /// `gui_web.use_system_font`: the operating system's font instead of IBM Plex
    /// Sans. Read-only for the GUI: saving keeps the value in the file.
    #[serde(default)]
    pub use_system_font: bool,
    /// `gui_web.theme`: 'system', 'light' or 'dark'. Saved on its own by
    /// `save_theme`; saving the other settings keeps the value in the file.
    #[serde(default)]
    pub theme: ThemeMode,
    /// `gui_web.minimum_output_height`: the smallest height of the output area in
    /// pixels (100 to 4000). Read-only for the GUI.
    #[serde(default = "default_minimum_output_height")]
    pub minimum_output_height: u16,
    /// `gui_web.title_bar`: 'custom' or 'native' (deew-gui, read at startup).
    /// Read-only for the GUI: saving keeps the value in the file.
    #[serde(default)]
    pub title_bar: TitleBar,
    /// `gui_web.window_size`: the size of the deew-gui window, '1100x900'.
    /// Read-only for the settings save: it is saved on its own by
    /// `save_window_size`, saving the settings keeps the value in the file.
    #[serde(default)]
    pub window_size: WindowSize,
}

fn default_minimum_output_height() -> u16 {
    320
}

fn default_scaling() -> u16 {
    100
}

impl Default for GuiSettings {
    fn default() -> Self {
        GuiSettings {
            progress: ProgressView::default(),
            show_advanced_options: false,
            output: String::new(),
            to_input: false,
            scaling: default_scaling(),
            use_system_font: false,
            theme: ThemeMode::default(),
            minimum_output_height: default_minimum_output_height(),
            title_bar: TitleBar::default(),
            window_size: WindowSize::default(),
        }
    }
}

/// `gui_web.minimum_output_height` in pixels: `320`, `'320'` or `'320px'`,
/// clamped to 100..=4000. Anything else gives 320.
fn parse_minimum_output_height(value: Option<&toml::Value>) -> u16 {
    let number = match value {
        Some(toml::Value::String(s)) => s
            .trim()
            .strip_suffix("px")
            .unwrap_or(s.trim())
            .trim()
            .parse::<i64>()
            .ok(),
        Some(toml::Value::Integer(i)) => Some(*i),
        _ => None,
    };
    number.map_or(default_minimum_output_height(), |n| {
        n.clamp(100, 4000) as u16
    })
}

/// `gui_web.window_size`: `'1100x900'` (spaces and an uppercase X are fine),
/// width clamped to 600..=16384 and height to 400..=16384 (the minimum size of
/// the window). Anything else gives 1100x900.
fn parse_window_size(value: Option<&toml::Value>) -> WindowSize {
    let size = value.and_then(toml::Value::as_str).and_then(|s| {
        let (w, h) = s.split_once(['x', 'X'])?;
        Some((w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?))
    });
    size.map_or(WindowSize::default(), |(width, height)| WindowSize {
        width: width.clamp(600, 16384),
        height: height.clamp(400, 16384),
    })
}

/// `gui_web.scaling` as a percent: `'125%'`, `'125'` or `125`, clamped to 80..=150.
/// Anything else gives 100.
fn parse_scaling(value: Option<&toml::Value>) -> u16 {
    let number = match value {
        Some(toml::Value::String(s)) => s
            .trim()
            .strip_suffix('%')
            .unwrap_or(s.trim())
            .trim()
            .parse::<i64>()
            .ok(),
        Some(toml::Value::Integer(i)) => Some(*i),
        _ => None,
    };
    number.map_or(100, |n| n.clamp(80, 150) as u16)
}

/// The settings plus read-only values for the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    pub settings: GuiSettings,
    /// The folder deew runs in (the home folder), empty when unknown.
    pub default_output: String,
    /// `defaults.ddp_mode` of the config (program default when missing).
    pub default_ddp_mode: String,
    /// `defaults.ddp_atmos_mode` of the config (program default when missing).
    pub default_ddp_atmos_mode: String,
    /// `defaults.ac4_ims_mode` of the config (program default when missing).
    pub default_ac4_ims_mode: String,
    /// `defaults.surround_phase_shift` of the config (true when missing).
    pub surround_phase_shift: bool,
    /// `defaults.low_pass_filter` of the config (true when missing).
    pub low_pass_filter: bool,
    /// `defaults.surround_3db_attenuation` of the config (false when missing).
    pub surround_3db_attenuation: bool,
    /// `defaults.truehdd_warp_mode` of the config (empty when missing or unknown).
    pub truehdd_warp_mode: String,
    /// `defaults.truehdd_bed_conform` of the config (false when missing).
    pub truehdd_bed_conform: bool,
    /// `defaults.truehdd_fill_gaps` of the config (true when missing).
    pub truehdd_fill_gaps: bool,
    /// `defaults.pipe` of the config: 'auto', 'always' or 'never' (`true` is
    /// 'auto', `false` is 'never'; 'auto' when missing or invalid).
    pub pipe: String,
    /// `defaults.output_template` of the config (`{stem}` when missing, empty or not a string).
    pub output_template: String,
    /// macOS runs this app from a temporary copy (see `cli::is_translocated`).
    pub translocated: bool,
}

impl Default for SettingsView {
    fn default() -> Self {
        SettingsView {
            settings: GuiSettings::default(),
            default_output: String::new(),
            default_ddp_mode: String::new(),
            default_ddp_atmos_mode: String::new(),
            default_ac4_ims_mode: String::new(),
            surround_phase_shift: true,
            low_pass_filter: true,
            surround_3db_attenuation: false,
            truehdd_warp_mode: String::new(),
            truehdd_bed_conform: false,
            truehdd_fill_gaps: true,
            pipe: "auto".to_string(),
            output_template: DEFAULT_OUTPUT_TEMPLATE.to_string(),
            translocated: false,
        }
    }
}

/// The output name template of a config without one.
const DEFAULT_OUTPUT_TEMPLATE: &str = "{stem}";

/// A config text parsed for reading, with its layout.
struct Doc {
    table: toml::Table,
    /// `config_version = 2` or newer: the keys are in the v2 places. Older
    /// configs are read from the v1 places (read-only fallback).
    v2: bool,
}

impl Doc {
    fn new(text: &str) -> Option<Doc> {
        let table = text.parse::<toml::Table>().ok()?;
        let v2 = version_is_2(&table);
        Some(Doc { table, v2 })
    }

    /// The value at the dotted path of the layout of this config.
    fn get(&self, v2_path: &str, v1_path: &str) -> Option<&toml::Value> {
        let path = if self.v2 { v2_path } else { v1_path };
        let mut parts = path.split('.');
        let mut value = self.table.get(parts.next()?)?;
        for part in parts {
            value = value.get(part)?;
        }
        Some(value)
    }
}

fn version_is_2(table: &toml::Table) -> bool {
    table
        .get("config_version")
        .and_then(toml::Value::as_integer)
        .is_some_and(|v| v >= 2)
}

/// True when the config text has `config_version = 2` (or newer), so the CLI
/// has already moved it to the v2 layout.
pub fn is_v2(text: &str) -> bool {
    text.parse::<toml::Table>()
        .ok()
        .is_some_and(|t| version_is_2(&t))
}

/// `defaults.output_template` (v1: `output.template`) of a config text; a
/// missing, empty or non-string value gives `{stem}`.
pub fn parse_output_template(text: &str) -> String {
    Doc::new(text)
        .and_then(|d| {
            d.get("defaults.output_template", "output.template")?
                .as_str()
                .map(str::to_string)
        })
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| DEFAULT_OUTPUT_TEMPLATE.to_string())
}

/// `defaults.pipe` (v1: top-level `pipe`) of a config text as 'auto', 'always'
/// or 'never': `true` is 'auto', `false` is 'never', a missing or invalid value
/// gives 'auto'.
pub fn parse_pipe(text: &str) -> String {
    let value = Doc::new(text).and_then(|d| d.get("defaults.pipe", "pipe").cloned());
    match value {
        Some(toml::Value::Boolean(false)) => "never",
        Some(toml::Value::String(s)) if s == "always" || s == "never" => {
            return s;
        }
        _ => "auto",
    }
    .to_string()
}

/// `defaults.surround_phase_shift`, `.low_pass_filter` and
/// `.surround_3db_attenuation` of a config text (v1: top-level keys); a
/// missing key or a value of the wrong type gives the program default (true,
/// true, false).
pub fn parse_dd_filters(text: &str) -> (bool, bool, bool) {
    let doc = Doc::new(text);
    let pick = |key: &str, default: bool| {
        doc.as_ref()
            .and_then(|d| d.get(&format!("defaults.{key}"), key)?.as_bool())
            .unwrap_or(default)
    };
    (
        pick("surround_phase_shift", true),
        pick("low_pass_filter", true),
        pick("surround_3db_attenuation", false),
    )
}

/// `defaults.truehdd_warp_mode` (empty when missing, empty or not one of
/// `normal`, `warping`, `prologiciix`, `loro`), `defaults.truehdd_bed_conform`
/// (false when missing or of the wrong type) and `defaults.truehdd_fill_gaps`
/// (true when missing or of the wrong type) of a config text (v1: top-level
/// keys).
pub fn parse_truehdd_options(text: &str) -> (String, bool, bool) {
    let doc = Doc::new(text);
    let warp_mode = doc
        .as_ref()
        .and_then(|d| {
            d.get("defaults.truehdd_warp_mode", "truehdd_warp_mode")?
                .as_str()
        })
        .filter(|v| ["normal", "warping", "prologiciix", "loro"].contains(v))
        .unwrap_or_default()
        .to_string();
    let bed_conform = doc
        .as_ref()
        .and_then(|d| {
            d.get("defaults.truehdd_bed_conform", "truehdd_bed_conform")?
                .as_bool()
        })
        .unwrap_or(false);
    let fill_gaps = doc
        .as_ref()
        .and_then(|d| {
            d.get("defaults.truehdd_fill_gaps", "truehdd_fill_gaps")?
                .as_bool()
        })
        .unwrap_or(true);
    (warp_mode, bed_conform, fill_gaps)
}

/// `defaults.ddp_mode`, `.ddp_atmos_mode` and `.ac4_ims_mode` of a config text
/// (v1: `default_modes.ddp` ...); a missing or unknown value gives the program
/// default.
pub fn parse_default_modes(text: &str) -> (String, String, String) {
    let doc = Doc::new(text);
    let pick = |v2: &str, v1: &str, allowed: &[&str], default: &str| {
        doc.as_ref()
            .and_then(|d| d.get(v2, v1)?.as_str())
            .filter(|v| allowed.contains(v))
            .unwrap_or(default)
            .to_string()
    };
    (
        pick(
            "defaults.ddp_mode",
            "default_modes.ddp",
            &["standard", "bluray"],
            "standard",
        ),
        pick(
            "defaults.ddp_atmos_mode",
            "default_modes.ddp_atmos",
            &["streaming", "standard", "bluray"],
            "streaming",
        ),
        pick(
            "defaults.ac4_ims_mode",
            "default_modes.ac4_ims",
            &["general", "music"],
            "general",
        ),
    )
}

impl SettingsView {
    pub fn new(settings: GuiSettings, config: Option<&Path>) -> SettingsView {
        let text = config
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        let (default_ddp_mode, default_ddp_atmos_mode, default_ac4_ims_mode) =
            parse_default_modes(&text);
        let (surround_phase_shift, low_pass_filter, surround_3db_attenuation) =
            parse_dd_filters(&text);
        let (truehdd_warp_mode, truehdd_bed_conform, truehdd_fill_gaps) =
            parse_truehdd_options(&text);
        let output_template = parse_output_template(&text);
        let pipe = parse_pipe(&text);
        SettingsView {
            settings,
            default_ddp_mode,
            default_ddp_atmos_mode,
            default_ac4_ims_mode,
            surround_phase_shift,
            low_pass_filter,
            surround_3db_attenuation,
            truehdd_warp_mode,
            truehdd_bed_conform,
            truehdd_fill_gaps,
            pipe,
            output_template,
            translocated: crate::cli::is_translocated(),
            default_output: std::env::home_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }
}

/// Comment above the `[gui_web]` section when it is added to an existing config.
const SECTION_COMMENT: &str = "# Settings of deew-gui and deew-web:
# progress: 'cli' shows the terminal output of the CLI, 'native' shows progress bars, warnings and pop-up prompts in the window.
# show_advanced_options: true shows the options that only the full help (-fh) of the CLI lists.
# scaling: zoom of the deew-gui window, '80%' to '150%' (deew-web uses the browser's zoom).
# window_size: width x height of the deew-gui window, saved when the window is resized.
# use_system_font: true uses the system's font instead of the bundled IBM Plex Sans.
# theme: 'system' follows the operating system, 'light' or 'dark' (deew-gui; deew-web keeps its own per browser).
# minimum_output_height: the smallest height of the output area (CLI output, progress, utilities) in pixels, the page scrolls when the window is smaller.
# title_bar: 'custom' draws deew-gui's own title bar, 'native' uses the operating system's (deew-gui, restart to apply).
";

/// Comment above the `[defaults]` keys when they are added to an existing config.
const OUTPUT_COMMENT: &str = "# Where the encoded files are saved.
# output_path: the output directory, empty uses the current directory.
#   You can override it with -o/--output.
# output_to_input: save each output next to its input file, this overrides output_path.
#   You can turn it on with -oi/--output-to-input.
";

const NOT_FOUND: &str = "config.toml does not exist yet, run deew once to create it";

/// A settings save on a config that is not in the v2 layout.
pub const OLD_LAYOUT: &str = "config.toml still has the old layout; run deew once to update it";

/// Reads the settings from the config text. Anything invalid (not TOML,
/// missing section or key, wrong type, unknown value) gives the default.
/// A config without `config_version = 2` is read from the v1 places.
pub fn parse(text: &str) -> GuiSettings {
    let Some(doc) = Doc::new(text) else {
        return GuiSettings::default();
    };
    let gui = |key: &str| doc.get(&format!("gui_web.{key}"), &format!("gui.{key}"));
    let progress = gui("progress")
        .and_then(|v| v.as_str())
        .and_then(ProgressView::from_str)
        .unwrap_or_default();
    let output = doc
        .get("defaults.output_path", "output.path")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let to_input = doc
        .get("defaults.output_to_input", "output.to_input")
        .and_then(|v| v.as_bool())
        .unwrap_or_default();
    let show_advanced_options = gui("show_advanced_options")
        .and_then(|v| v.as_bool())
        .unwrap_or_default();
    let scaling = parse_scaling(gui("scaling"));
    let window_size = parse_window_size(gui("window_size"));
    let use_system_font = gui("use_system_font")
        .and_then(|v| v.as_bool())
        .unwrap_or_default();
    let theme = gui("theme")
        .and_then(|v| v.as_str())
        .and_then(ThemeMode::from_str)
        .unwrap_or_default();
    let minimum_output_height = parse_minimum_output_height(gui("minimum_output_height"));
    let title_bar = gui("title_bar")
        .and_then(|v| v.as_str())
        .and_then(TitleBar::from_str)
        .unwrap_or_default();
    GuiSettings {
        progress,
        show_advanced_options,
        output,
        to_input,
        scaling,
        use_system_font,
        theme,
        minimum_output_height,
        title_bar,
        window_size,
    }
}

/// A TOML string value: literal (single-quoted) when possible, so Windows
/// paths keep their backslashes, else a basic string with escapes.
fn output_value(output: &str) -> Result<Value, String> {
    let text = if output.contains('\'') || output.chars().any(|c| c.is_control()) {
        Value::from(output).to_string()
    } else {
        format!("'{output}'")
    };
    text.trim()
        .parse()
        .map_err(|e| format!("internal error: {e}"))
}

/// A single-quoted literal string value, like the other values of the template.
fn literal(text: &str) -> Result<Value, String> {
    format!("'{text}'")
        .parse()
        .map_err(|e| format!("internal error: {e}"))
}

/// Replaces the value keeping its decor, or inserts the key indented.
fn set_key(table: &mut Table, name: &str, value: Value) {
    match table.get_mut(name) {
        Some(Item::Value(old)) => {
            let mut new = value;
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
        _ => {
            table.insert(name, Item::Value(value));
            if let Some(mut key) = table.key_mut(name) {
                key.leaf_decor_mut().set_prefix("    ");
            }
        }
    }
}

/// Sets keys in the existing table `name`. Returns false when the document
/// has no such table.
fn edit_section(
    doc: &mut DocumentMut,
    name: &str,
    keys: Vec<(&str, Value)>,
) -> Result<bool, String> {
    match doc.get_mut(name) {
        None => Ok(false),
        Some(item) => {
            let table: &mut Table = item
                .as_table_mut()
                .ok_or_else(|| format!("[{name}] in config.toml is not a table"))?;
            for (key, value) in keys {
                set_key(table, key, value);
            }
            Ok(true)
        }
    }
}

fn bool_value(value: bool) -> Value {
    Value::from(value)
}

/// The keys of a new `[gui_web]` section.
fn gui_web_keys(settings: &GuiSettings) -> Result<Vec<(&'static str, Value)>, String> {
    Ok(vec![
        ("progress", literal(settings.progress.as_str())?),
        (
            "show_advanced_options",
            bool_value(settings.show_advanced_options),
        ),
        ("scaling", literal(&format!("{}%", settings.scaling))?),
        ("window_size", literal(&settings.window_size.as_text())?),
        ("use_system_font", bool_value(settings.use_system_font)),
        ("theme", literal(settings.theme.as_str())?),
        (
            "minimum_output_height",
            Value::from(i64::from(settings.minimum_output_height)),
        ),
        ("title_bar", literal(settings.title_bar.as_str())?),
    ])
}

/// The text of a new `[gui_web]` section (with its comment).
fn gui_web_block(s: &GuiSettings) -> String {
    format!(
        "{SECTION_COMMENT}[gui_web]\n    progress = '{}'\n    show_advanced_options = {}\n    scaling = '{}%'\n    window_size = '{}'\n    use_system_font = {}\n    theme = '{}'\n    minimum_output_height = {}\n    title_bar = '{}'\n",
        s.progress.as_str(),
        s.show_advanced_options,
        s.scaling,
        s.window_size.as_text(),
        s.use_system_font,
        s.theme.as_str(),
        s.minimum_output_height,
        s.title_bar.as_str()
    )
}

/// Parses the config text for editing; it has to be in the v2 layout.
fn parse_v2_for_edit(text: &str) -> Result<DocumentMut, String> {
    let doc = text
        .parse::<DocumentMut>()
        .map_err(|e| format!("config.toml is not valid TOML: {e}"))?;
    let v2 = doc
        .get("config_version")
        .and_then(Item::as_integer)
        .is_some_and(|v| v >= 2);
    if v2 {
        Ok(doc)
    } else {
        Err(OLD_LAYOUT.to_string())
    }
}

/// Sets `keys` in an existing `[gui_web]`. A `[gui_web]` that only exists
/// through `[gui_web.web_users]` gets all keys of a new section (`full`),
/// placed before the subtable. Returns false when there is no `[gui_web]`.
fn edit_gui_web(
    doc: &mut DocumentMut,
    keys: Vec<(&str, Value)>,
    full: &GuiSettings,
) -> Result<bool, String> {
    let Some(item) = doc.get_mut("gui_web") else {
        return Ok(false);
    };
    let table = item
        .as_table_mut()
        .ok_or("[gui_web] in config.toml is not a table")?;
    let only_subtables = table.is_implicit() && table.iter().all(|(_, v)| v.is_table());
    if only_subtables {
        for (key, value) in gui_web_keys(full)? {
            set_key(table, key, value);
        }
        table.set_implicit(false);
        table.decor_mut().set_prefix(format!("\n{SECTION_COMMENT}"));
    } else {
        for (key, value) in keys {
            set_key(table, key, value);
        }
        // Every GUI save fills in this key when it is missing; a value that is
        // there (also `true`) is kept.
        if !table.contains_key("show_advanced_options") {
            set_key(table, "show_advanced_options", bool_value(false));
        }
    }
    Ok(true)
}

fn blank_line(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
}

/// Returns the config text with `gui_web.progress`, `defaults.output_path` and
/// `defaults.output_to_input` set, everything else kept. Errors when the
/// config is not in the v2 layout.
pub fn update_text(text: &str, settings: &GuiSettings) -> Result<String, String> {
    let mut doc = parse_v2_for_edit(text)?;
    let path = output_value(&settings.output)?;

    let had_gui = edit_gui_web(
        &mut doc,
        vec![
            ("progress", literal(settings.progress.as_str())?),
            (
                "show_advanced_options",
                bool_value(settings.show_advanced_options),
            ),
        ],
        settings,
    )?;
    let had_defaults = edit_section(
        &mut doc,
        "defaults",
        vec![
            ("output_path", path.clone()),
            ("output_to_input", bool_value(settings.to_input)),
        ],
    )?;
    let mut out = doc.to_string();
    if had_gui && had_defaults {
        return Ok(out);
    }
    // Missing sections are appended, each after one blank line.
    if !had_defaults {
        blank_line(&mut out);
        out.push_str(OUTPUT_COMMENT);
        out.push_str(&format!(
            "[defaults]\n    output_path = {}\n    output_to_input = {}\n",
            path, settings.to_input
        ));
    }
    if !had_gui {
        blank_line(&mut out);
        out.push_str(&gui_web_block(settings));
    }
    Ok(out)
}

/// Returns the config text with only the `gui_web` key `name` set, everything
/// else kept. A missing `[gui_web]` section is added with `full`'s values.
fn update_gui_key_text(
    text: &str,
    name: &'static str,
    value: Value,
    full: &GuiSettings,
) -> Result<String, String> {
    let mut doc = parse_v2_for_edit(text)?;
    if edit_gui_web(&mut doc, vec![(name, value)], full)? {
        return Ok(doc.to_string());
    }
    let mut out = doc.to_string();
    blank_line(&mut out);
    out.push_str(&gui_web_block(full));
    Ok(out)
}

/// Returns the config text with only `gui_web.theme` set (and a missing
/// `gui_web.show_advanced_options` added as false), everything else kept. A
/// missing `[gui_web]` section is added with the default values.
pub fn update_theme_text(text: &str, theme: ThemeMode) -> Result<String, String> {
    let full = GuiSettings {
        theme,
        ..GuiSettings::default()
    };
    update_gui_key_text(text, "theme", literal(theme.as_str())?, &full)
}

/// Returns the config text with only `gui_web.window_size` set (and a missing
/// `gui_web.show_advanced_options` added as false), everything else kept. A
/// missing `[gui_web]` section is added with the default values.
pub fn update_window_size_text(text: &str, size: WindowSize) -> Result<String, String> {
    let full = GuiSettings {
        window_size: size,
        ..GuiSettings::default()
    };
    update_gui_key_text(text, "window_size", literal(&size.as_text())?, &full)
}

/// Settings from the config file; the default without a path or file.
pub fn load(path: Option<&Path>) -> GuiSettings {
    path.and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| parse(&text))
        .unwrap_or_default()
}

/// The saves are read-modify-write and can come from two threads (the
/// settings command and the window size worker).
static SAVE_LOCK: Mutex<()> = Mutex::new(());

/// Edits the existing config file with `update` (the text in, the new text out).
/// The file is not created: a config with only `[gui_web]` would make the CLI
/// fail on missing keys.
fn save_with(
    path: Option<&Path>,
    update: impl FnOnce(&str) -> Result<String, String>,
) -> Result<(), String> {
    let _guard = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = path.filter(|path| path.is_file()).ok_or(NOT_FOUND)?;
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("cannot read config.toml: {e}"))?;
    let updated = update(&text)?;
    if updated != text {
        std::fs::write(path, updated).map_err(|e| format!("cannot write config.toml: {e}"))?;
    }
    Ok(())
}

/// Writes the settings into the existing config file.
pub fn save(path: Option<&Path>, settings: &GuiSettings) -> Result<(), String> {
    save_with(path, |text| update_text(text, settings))
}

/// Writes only `gui_web.theme` into the existing config file.
pub fn save_theme(path: Option<&Path>, theme: ThemeMode) -> Result<(), String> {
    save_with(path, |text| update_theme_text(text, theme))
}

/// Writes only `gui_web.window_size` into the existing config file.
pub fn save_window_size(path: Option<&Path>, size: WindowSize) -> Result<(), String> {
    save_with(path, |text| update_window_size_text(text, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = include_str!("../testdata/config_v2.toml");
    fn native() -> GuiSettings {
        GuiSettings {
            progress: ProgressView::Native,
            show_advanced_options: true,
            ..GuiSettings::default()
        }
    }

    #[test]
    fn template_round_trip_keeps_everything_else() {
        let updated = update_text(TEMPLATE, &native()).unwrap();
        assert_eq!(parse(&updated), native());
        assert_eq!(
            updated,
            TEMPLATE
                .replace("progress = 'cli'", "progress = 'native'")
                .replace(
                    "show_advanced_options = false",
                    "show_advanced_options = true"
                )
        );
        // A config without the key gets it.
        let without: String = TEMPLATE
            .lines()
            .filter(|l| !l.contains("show_advanced_options"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(parse(&update_text(&without, &native()).unwrap()).show_advanced_options);

        let back = update_text(&updated, &GuiSettings::default()).unwrap();
        assert_eq!(parse(&back), GuiSettings::default());
        assert_eq!(
            back,
            update_text(TEMPLATE, &GuiSettings::default()).unwrap()
        );
        // Setting the same value again changes nothing.
        assert_eq!(update_text(&updated, &native()).unwrap(), updated);
    }

    #[test]
    fn window_size_is_updated_alone() {
        let size = WindowSize {
            width: 1300,
            height: 750,
        };
        let updated = update_window_size_text(TEMPLATE, size).unwrap();
        assert_eq!(updated, TEMPLATE.replace("'1100x900'", "'1300x750'"));
        assert_eq!(parse(&updated).window_size, size);

        let without = TEMPLATE.replace("    window_size = '1100x900' # width x height, saved when the window is resized (GUI only)\n", "");
        assert_ne!(without, TEMPLATE);
        let added = update_window_size_text(&without, size).unwrap();
        assert_eq!(parse(&added).window_size, size);

        let text = |v: &str| TEMPLATE.replace("'1100x900'", v);
        assert_eq!(parse(&text("' 700 X 500 '")).window_size.width, 700);
        for bad in ["'big'", "'1100'", "5", "'-1x900'"] {
            assert_eq!(parse(&text(bad)).window_size, WindowSize::default());
        }
        assert_eq!(
            parse(&text("'10x99999'")).window_size,
            WindowSize {
                width: 600,
                height: 16384
            }
        );
        assert_eq!(parse(&without).window_size, WindowSize::default());

        // A missing show_advanced_options is added as false, `true` is kept.
        let no_show: String = TEMPLATE
            .lines()
            .filter(|l| !l.contains("show_advanced_options"))
            .map(|l| format!("{l}\n"))
            .collect();
        for text in [
            update_window_size_text(&no_show, size).unwrap(),
            update_theme_text(&no_show, ThemeMode::Dark).unwrap(),
        ] {
            assert!(text.contains("    show_advanced_options = false\n"));
        }
        let shown = TEMPLATE.replace(
            "show_advanced_options = false",
            "show_advanced_options = true",
        );
        let kept = update_window_size_text(&shown, size).unwrap();
        assert!(parse(&kept).show_advanced_options);
        assert!(parse(&update_theme_text(&shown, ThemeMode::Dark).unwrap()).show_advanced_options);
    }

    #[test]
    fn invalid_toml_leaves_the_file_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "a = [\n").unwrap();
        assert!(save(Some(&path), &native()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a = [\n");
        assert_eq!(load(Some(&path)), GuiSettings::default());
    }
}
