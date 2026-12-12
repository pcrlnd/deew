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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{
        Ac4ImsMode, DdpAtmosMode, DdpMode, MaxInstances, PipeMode, SummarySection, SummarySections,
        WarpMode,
    };

    const V1_TEMPLATE: &str = include_str!("../tests/fixtures/config_v1.toml");

    /// The old template with every value changed.
    fn changed_v1() -> String {
        fn sub_in(t: &mut String, from: &str, to: &str) {
            assert!(t.contains(from), "{from}");
            *t = t.replacen(from, to, 1);
        }
        let mut t = V1_TEMPLATE.to_string();
        macro_rules! sub {
            ($from:expr, $to:expr $(,)?) => {
                sub_in(&mut t, $from, $to)
            };
        }
        sub!("temp_path = ''", "temp_path = '/data/tmp'");
        sub!("logo = 1", "logo = 3");
        sub!("max_instances = '50%'", "max_instances = 3");
        sub!(
            "surround_phase_shift = true",
            "surround_phase_shift = false"
        );
        sub!("low_pass_filter = true", "low_pass_filter = false");
        sub!(
            "surround_3db_attenuation = false",
            "surround_3db_attenuation = true",
        );
        sub!("truehdd_warp_mode = ''", "truehdd_warp_mode = 'loro'");
        sub!("truehdd_bed_conform = false", "truehdd_bed_conform = true");
        sub!("pipe = 'auto'", "pipe = 'always'");
        sub!("    path = ''", "    path = '/out'");
        sub!("to_input = false", "to_input = true");
        sub!("template = '{stem}'", "template = '{stem}.{lang}'");
        for (i, key) in BITRATE_KEYS.iter().enumerate() {
            let old = format!("    {key} = ");
            let start = t.find(&old).unwrap_or_else(|| panic!("{key}"));
            let end = start + t[start..].find('\n').unwrap();
            t.replace_range(start..end, &format!("    {key} = {}", 100 + i));
        }
        sub!("ddp = 'standard'", "ddp = 'bluray'");
        sub!("ddp_atmos = 'streaming'", "ddp_atmos = 'bluray'");
        sub!("ac4_ims = 'general'", "ac4_ims = 'music'");
        sub!("deew_info = true", "deew_info = false");
        sub!("binaries = true", "binaries = false");
        sub!("user = ''", "user = 'alice'");
        sub!("pass = ''", "pass = '$argon2id$v=19$abc'");
        sub!("progress = 'cli'", "progress = 'native'");
        sub!("scaling = '100%'", "scaling = '120%'");
        sub!("use_system_font = false", "use_system_font = true");
        sub!("theme = 'system'", "theme = 'dark'");
        sub!("minimum_output_height = 320", "minimum_output_height = 500");
        sub!("title_bar = 'custom'", "title_bar = 'native'");
        t
    }

    #[test]
    fn every_value_lands_at_its_new_place() {
        let text = migrate_v1_to_v2(&changed_v1()).unwrap();
        let c = Config::parse(&text).unwrap();
        assert_eq!(c.temp_path, "/data/tmp");
        assert_eq!(c.max_instances, MaxInstances::Count(3));
        assert!(!c.surround_phase_shift && !c.low_pass_filter && c.surround_3db_attenuation);
        assert_eq!(c.truehdd_warp_mode, Some(WarpMode::Loro));
        assert!(c.truehdd_bed_conform);
        assert!(c.truehdd_fill_gaps);
        assert_eq!(c.pipe, PipeMode::Always);
        assert_eq!(c.output.path, "/out");
        assert!(c.output.to_input);
        assert_eq!(c.output.template, "{stem}.{lang}");
        assert_eq!(c.default_modes.ddp, DdpMode::Bluray);
        assert_eq!(c.default_modes.ddp_atmos, DdpAtmosMode::Bluray);
        assert_eq!(c.default_modes.ac4_ims, Ac4ImsMode::Music);
        let b = &c.default_bitrates;
        assert_eq!((b.dd_1_0, b.dd_2_0, b.dd_5_1), (100, 101, 102));
        assert_eq!((b.ddp_7_1_standard, b.ddp_atmos_bluray), (106, 110));
        assert_eq!((b.ac4_ims, b.aac_2_0), (114, 115));
        let s = &c.summary_sections;
        assert!(!s.has(SummarySection::DeewInfo) && !s.has(SummarySection::Binaries));
        assert!(
            s.has(SummarySection::InputInfo)
                && s.has(SummarySection::OutputInfo)
                && s.has(SummarySection::Other)
        );

        let t: toml::Table = text.parse().unwrap();
        assert_eq!(t["config_version"].as_integer(), Some(2));
        assert_eq!(t["logo"].as_integer(), Some(3));
        let users = t["gui_web"]["web_users"].as_table().unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(users["alice"].as_str(), Some("$argon2id$v=19$abc"));
        let g = t["gui_web"].as_table().unwrap();
        assert_eq!(g["progress"].as_str(), Some("native"));
        assert_eq!(g["scaling"].as_str(), Some("120%"));
        assert_eq!(g["use_system_font"].as_bool(), Some(true));
        assert_eq!(g["theme"].as_str(), Some("dark"));
        assert_eq!(g["minimum_output_height"].as_integer(), Some(500));
        assert_eq!(g["title_bar"].as_str(), Some("native"));
        for old in [
            "output",
            "default_bitrates",
            "default_modes",
            "deew_web",
            "gui",
        ] {
            assert!(!t.contains_key(old), "{old}");
        }
    }

    #[test]
    fn template_comments_survive() {
        let text = migrate_v1_to_v2(&changed_v1()).unwrap();
        for comment in [
            "# 1-3, 0: off (deew -pl shows them)",
            "# parallel encodes: a number or % of CPU threads",
            "# save each output next to its input",
            "# standard (E-AC-3 only) / bluray (AC-3 core + E-AC-3)",
            "# kbps, deew -lb lists the valid values",
            "# custom / native (GUI only)",
            "# name = 'hash' from deew-web --hash-password, empty: no login",
            "# deew_info, binaries, input_info, output_info, other",
        ] {
            assert!(text.contains(comment), "{comment}");
        }
        assert!(text.contains("    max_instances = 3 # parallel"), "{text}");
        assert!(text.contains("    pipe = 'always' # ffmpeg"), "{text}");
        assert!(text.contains("summary_sections = ['input_info', 'output_info', 'other'] #"));
        assert!(text.starts_with("# Config documentation:"));
    }

    #[test]
    fn an_unchanged_old_template_gives_the_new_defaults() {
        let text = migrate_v1_to_v2(V1_TEMPLATE).unwrap();
        let mut new = Config::parse(CONFIG_TEMPLATE).unwrap();
        let c = Config::parse(&text).unwrap();
        // the old template showed every section, the new one three
        new.summary_sections = c.summary_sections.clone();
        assert_eq!(format!("{c:?}"), format!("{new:?}"));
        // the all-true sections of the old template stay all shown
        assert_eq!(c.summary_sections.order, SummarySections::all().order);
    }

    #[test]
    fn empty_deew_web_gives_empty_web_users() {
        let text = migrate_v1_to_v2(V1_TEMPLATE).unwrap();
        let t: toml::Table = text.parse().unwrap();
        assert!(t["gui_web"]["web_users"].as_table().unwrap().is_empty());
        for (user, pass) in [("bob", ""), ("", "x")] {
            let v1 = V1_TEMPLATE
                .replace("user = ''", &format!("user = '{user}'"))
                .replace("pass = ''", &format!("pass = '{pass}'"));
            let t: toml::Table = migrate_v1_to_v2(&v1).unwrap().parse().unwrap();
            assert!(t["gui_web"]["web_users"].as_table().unwrap().is_empty());
        }
    }

    #[test]
    fn web_user_names_are_quoted_when_needed() {
        let v1 = V1_TEMPLATE
            .replace("user = ''", "user = 'a b.c'")
            .replace("pass = ''", "pass = 'h'");
        let t: toml::Table = migrate_v1_to_v2(&v1).unwrap().parse().unwrap();
        assert_eq!(t["gui_web"]["web_users"]["a b.c"].as_str(), Some("h"));
    }

    #[test]
    fn old_pipe_booleans() {
        for (old, want) in [
            ("true", PipeMode::Auto),
            ("false", PipeMode::Never),
            ("'never'", PipeMode::Never),
        ] {
            let v1 = V1_TEMPLATE.replace("pipe = 'auto'", &format!("pipe = {old}"));
            let text = migrate_v1_to_v2(&v1).unwrap();
            assert_eq!(Config::parse(&text).unwrap().pipe, want, "{old}");
        }
        let text = migrate_v1_to_v2(&V1_TEMPLATE.replace("pipe = 'auto'", "pipe = false")).unwrap();
        assert!(text.contains("pipe = 'never' # ffmpeg"));
    }

    #[test]
    fn summary_sections_become_a_list() {
        let v1 = V1_TEMPLATE
            .replace("deew_info = true", "deew_info = false")
            .replace("input_info = true", "input_info = false")
            .replace("other = true", "other = false");
        let text = migrate_v1_to_v2(&v1).unwrap();
        assert!(
            text.contains("summary_sections = ['binaries', 'output_info'] #"),
            "{text}"
        );
        let mut all_off = V1_TEMPLATE.to_string();
        for name in SUMMARY_SECTION_NAMES {
            all_off = all_off.replace(&format!("{name} = true"), &format!("{name} = false"));
        }
        let text = migrate_v1_to_v2(&all_off).unwrap();
        let s = Config::parse(&text).unwrap().summary_sections;
        assert!(s.order.is_empty());
    }

    #[test]
    fn a_partial_old_config_still_migrates() {
        let old = "temp_path = '/t'\nlogo = 2\nmax_instances = 4\n\
            [default_bitrates]\ndd_1_0 = 111\nddp_7_1 = 1536\n\
            [gui]\noutput = '/x'\n";
        let text = migrate_v1_to_v2(old).unwrap();
        let c = Config::parse(&text).unwrap();
        assert_eq!(c.temp_path, "/t");
        assert_eq!(c.max_instances, MaxInstances::Count(4));
        assert_eq!(c.default_bitrates.dd_1_0, 111);
        assert_eq!(c.default_bitrates.dd_2_0, 256);
        assert!(
            c.summary_sections.has(SummarySection::InputInfo)
                && !c.summary_sections.has(SummarySection::DeewInfo)
        );
        assert!(!text.contains("ddp_7_1 ") && !text.contains("/x"));
        let t: toml::Table = text.parse().unwrap();
        assert_eq!(t["logo"].as_integer(), Some(2));
        assert_eq!(t["config_version"].as_integer(), Some(2));
        assert!(migrate_v1_to_v2("").is_ok());
    }

    #[test]
    fn an_invalid_old_value_is_an_error() {
        let e = migrate_v1_to_v2("truehdd_warp_mode = 'x'\n").unwrap_err();
        assert!(e.contains("warp"), "{e}");
        assert!(migrate_v1_to_v2("a = = 1").is_err());
    }

    #[test]
    fn file_migration_makes_backups() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.toml");
        std::fs::write(&config, changed_v1()).unwrap();
        let backup = migrate_file(&config).unwrap().unwrap();
        assert_eq!(backup.file_name().unwrap(), "config_v1.toml");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), changed_v1());
        let new = std::fs::read_to_string(&config).unwrap();
        assert!(new.contains("config_version = 2"));
        assert_eq!(migrate_file(&config).unwrap(), None);
        // a second old config does not overwrite the first backup
        std::fs::write(&config, V1_TEMPLATE).unwrap();
        let backup = migrate_file(&config).unwrap().unwrap();
        assert_eq!(backup.file_name().unwrap(), "config_v1_2.toml");
        std::fs::write(&config, V1_TEMPLATE).unwrap();
        let backup = migrate_file(&config).unwrap().unwrap();
        assert_eq!(backup.file_name().unwrap(), "config_v1_3.toml");
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".new-"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn a_failed_migration_leaves_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.toml");
        std::fs::write(&config, "truehdd_warp_mode = 'x'\n").unwrap();
        assert!(migrate_file(&config).is_err());
        assert_eq!(
            std::fs::read_to_string(&config).unwrap(),
            "truehdd_warp_mode = 'x'\n"
        );
        assert!(!dir.path().join("config_v1.toml").exists());
    }
}
