//! Migration of the old (v1) config layout to the current one (v2).
//!
//! The new text starts from the config template, so its comments and layout
//! stay; each value of the old file is written into its new place, keeping
//! the template's inline comment.

use crate::config::{BITRATE_KEYS, CONFIG_TEMPLATE, Config, SUMMARY_SECTION_NAMES};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Value};

/// Old top-level key -> new place.
const TOP_LEVEL: [&str; 8] = [
    "temp_path",
    "max_instances",
    "pipe",
    "surround_phase_shift",
    "low_pass_filter",
    "surround_3db_attenuation",
    "truehdd_warp_mode",
    "truehdd_bed_conform",
];

/// (old path, new path) of the other keys.
const MOVED: [(&[&str], &[&str]); 13] = [
    (&["logo"], &["logo"]),
    (&["output", "path"], &["defaults", "output_path"]),
    (&["output", "to_input"], &["defaults", "output_to_input"]),
    (&["output", "template"], &["defaults", "output_template"]),
    (&["default_modes", "ddp"], &["defaults", "ddp_mode"]),
    (
        &["default_modes", "ddp_atmos"],
        &["defaults", "ddp_atmos_mode"],
    ),
    (&["default_modes", "ac4_ims"], &["defaults", "ac4_ims_mode"]),
    (&["gui", "progress"], &["gui_web", "progress"]),
    (&["gui", "scaling"], &["gui_web", "scaling"]),
    (&["gui", "use_system_font"], &["gui_web", "use_system_font"]),
    (&["gui", "theme"], &["gui_web", "theme"]),
    (
        &["gui", "minimum_output_height"],
        &["gui_web", "minimum_output_height"],
    ),
    (&["gui", "title_bar"], &["gui_web", "title_bar"]),
];

fn lookup<'a>(table: &'a toml::Table, path: &[&str]) -> Option<&'a toml::Value> {
    let (last, parents) = path.split_last()?;
    let mut table = table;
    for key in parents {
        table = table.get(*key)?.as_table()?;
    }
    table.get(*last)
}

/// A string as a TOML literal (single quotes) when that is possible, like the template's.
fn string_value(s: &str) -> Value {
    if !s.contains('\'')
        && !s.chars().any(char::is_control)
        && let Ok(literal) = format!("'{s}'").parse::<Value>()
    {
        return literal;
    }
    Value::from(s)
}

fn convert(value: &toml::Value) -> Result<Value, String> {
    match value {
        toml::Value::String(s) => Ok(string_value(s)),
        other => other
            .to_string()
            .parse::<Value>()
            .map_err(|e| format!("cannot convert the config value {other}: {e}")),
    }
}

/// Write `new` at `path` of the document, keeping the decor (the inline
/// comment) of the template's value; a key the template doesn't have is added.
fn set(doc: &mut DocumentMut, path: &[&str], mut new: Value) -> Result<(), String> {
    let (last, parents) = path.split_last().expect("path");
    let mut table = doc.as_table_mut() as &mut dyn toml_edit::TableLike;
    for key in parents {
        table = table
            .get_mut(key)
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| format!("the config template has no [{}]", parents.join(".")))?;
    }
    if let Some(item) = table.get_mut(last) {
        if let Some(old) = item.as_value() {
            *new.decor_mut() = old.decor().clone();
        }
        *item = Item::Value(new);
    } else {
        table.insert(last, Item::Value(new));
        if let Some(mut key) = table.key_mut(last) {
            key.leaf_decor_mut().set_prefix("    ");
        }
    }
    Ok(())
}

/// The old text as v2 text. Values the old file doesn't have keep the
/// template's defaults; keys that are not known are dropped.
pub fn migrate_v1_to_v2(v1_text: &str) -> Result<String, String> {
    let old: toml::Table = v1_text
        .parse()
        .map_err(|e: toml::de::Error| e.to_string())?;
    let mut doc: DocumentMut = CONFIG_TEMPLATE
        .parse()
        .map_err(|e: toml_edit::TomlError| format!("the config template: {e}"))?;

    for key in TOP_LEVEL {
        if let Some(value) = lookup(&old, &[key]) {
            let new = match (key, value) {
                ("pipe", toml::Value::Boolean(true)) => string_value("auto"),
                ("pipe", toml::Value::Boolean(false)) => string_value("never"),
                _ => convert(value)?,
            };
            set(&mut doc, &["defaults", key], new)?;
        }
    }
    for (from, to) in MOVED {
        if let Some(value) = lookup(&old, from) {
            set(&mut doc, to, convert(value)?)?;
        }
    }
    for key in BITRATE_KEYS {
        if let Some(value) = lookup(&old, &["default_bitrates", key]) {
            set(&mut doc, &["defaults", "bitrates", key], convert(value)?)?;
        }
    }

    if let Some(toml::Value::Table(sections)) = old.get("summary_sections") {
        let shown: Vec<String> = SUMMARY_SECTION_NAMES
            .iter()
            .filter(|name| sections.get(**name).and_then(|v| v.as_bool()) == Some(true))
            .map(|name| format!("'{name}'"))
            .collect();
        let list: Value = format!("[{}]", shown.join(", "))
            .parse()
            .map_err(|e: toml_edit::TomlError| e.to_string())?;
        set(&mut doc, &["summary_sections"], list)?;
    }

    if let (Some(toml::Value::String(user)), Some(toml::Value::String(pass))) = (
        lookup(&old, &["deew_web", "user"]),
        lookup(&old, &["deew_web", "pass"]),
    ) && !user.is_empty()
        && !pass.is_empty()
    {
        set(
            &mut doc,
            &["gui_web", "web_users", user],
            string_value(pass),
        )?;
    }

    let text = doc.to_string();
    Config::parse(&text).map_err(|e| format!("invalid config: {e}"))?;
    Ok(text)
}

/// `config_v1.toml` next to the config, or `config_v1_2.toml`, `config_v1_3.toml`, ...
fn backup_path(config: &Path) -> PathBuf {
    let dir = config.parent().unwrap_or_else(|| Path::new("."));
    let first = dir.join("config_v1.toml");
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("config_v1_{n}.toml")))
        .find(|p| !p.exists())
        .expect("a free name")
}

/// Migrate the config file when it is an old (v1) one: the original is copied
/// to the backup first, the new text is written through a temp file and a rename.
/// Returns the backup's path, or `None` when the file needed no migration.
/// On an error the original file is untouched.
pub fn migrate_file(config: &Path) -> Result<Option<PathBuf>, String> {
    let text = std::fs::read_to_string(config)
        .map_err(|e| format!("failed to read {}: {e}", config.display()))?;
    let table: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| format!("failed to parse {}: {e}", config.display()))?;
    if table.contains_key("config_version") {
        return Ok(None);
    }
    let new_text = migrate_v1_to_v2(&text)
        .map_err(|e| format!("failed to migrate {}: {e}", config.display()))?;

    let backup = backup_path(config);
    std::fs::copy(config, &backup)
        .map_err(|e| format!("failed to save the old config as {}: {e}", backup.display()))?;
    let tmp = config.with_file_name(format!("config.toml.new-{}", std::process::id()));
    let written = std::fs::write(&tmp, &new_text).and_then(|()| std::fs::rename(&tmp, config));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&backup);
        return Err(format!("failed to write {}: {e}", config.display()));
    }
    Ok(Some(backup))
}
