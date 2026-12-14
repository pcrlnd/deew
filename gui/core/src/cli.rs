//! Discovery and version of the deew CLI that the GUI runs.

use crate::settings::{GuiSettings, SettingsView};
use std::path::{Path, PathBuf};

/// File names under which the deew CLI is looked up in the deew folder.
///
/// Tauri places the bundled `externalBin` sidecar next to the main executable
/// without the target triple, so it is named `deew` (`deew.exe` on Windows).
/// On other platforms the CLI release assets are also accepted, so that
/// downloading the CLI and the GUI into one folder is enough:
/// `deew-macos`, `deew-linux`, and `deew_linux`.
pub fn sidecar_candidates(dir: &Path, windows: bool) -> Vec<PathBuf> {
    let names: &[&str] = if windows {
        &["deew.exe"]
    } else {
        &["deew", "deew-macos", "deew-linux", "deew_linux"]
    };
    names.iter().map(|name| dir.join(name)).collect()
}

/// The first candidate in `dir` that is a file, or an error listing them all.
pub fn find_sidecar(dir: &Path, windows: bool) -> Result<PathBuf, String> {
    let candidates = sidecar_candidates(dir, windows);
    match candidates.iter().find(|path| path.is_file()) {
        Some(path) => Ok(path.clone()),
        None => {
            let tried: String = candidates
                .iter()
                .map(|path| format!("\n  {}", path.display()))
                .collect();
            Err(format!(
                "the deew CLI was not found in {}. Looked for:{tried}\nUse Utilities \u{2192} Update and install all to download it.",
                dir.display()
            ))
        }
    }
}

/// Path of the deew CLI, located in the deew folder (see [`deew_dir`] and
/// [`sidecar_candidates`] for the accepted names).
pub fn sidecar_path() -> Result<PathBuf, String> {
    find_sidecar(&deew_dir()?, cfg!(windows))
}

/// Whether the deew CLI is present in the deew folder.
pub fn cli_found() -> bool {
    sidecar_path().is_ok()
}

/// The deew folder: where the CLI, `config.toml`, `dee/`, the tools and
/// `temp` live. See [`deew_dir_for`] for the rules.
pub fn deew_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate the app: {e}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| "cannot locate the app directory".to_string())?;
    Ok(deew_dir_for(dir, std::env::home_dir().as_deref()))
}

/// The deew folder for a program in `exe_dir`:
/// - not inside a macOS app bundle (`<name>.app/Contents/MacOS`): `exe_dir`
///   itself (Windows, Linux, deew-web);
/// - in a bundle in `/Applications` or `$HOME/Applications`, or run
///   translocated by macOS (a path with an `AppTranslocation` component):
///   `$HOME/Library/Application Support/deew`;
/// - in a bundle elsewhere (portable): the folder containing the `.app`.
///
/// Without a home folder the last rule applies to every bundle.
pub fn deew_dir_for(exe_dir: &Path, home: Option<&Path>) -> PathBuf {
    if let Some(app) = app_bundle(exe_dir)
        && let Some(home) = home
        && !home.as_os_str().is_empty()
    {
        let parent = app.parent();
        let installed = parent == Some(Path::new("/Applications"))
            || parent == Some(&home.join("Applications"));
        if installed || is_translocated_dir(exe_dir) {
            return home.join("Library/Application Support/deew");
        }
    }
    outside_app_bundle(exe_dir)
}

/// Whether `dir` is under the random folder macOS moves a downloaded,
/// quarantined app to when it is run from where it was unpacked.
pub fn is_translocated_dir(dir: &Path) -> bool {
    dir.components()
        .any(|c| c.as_os_str() == "AppTranslocation")
}

/// Whether this program runs translocated (macOS only in practice).
pub fn is_translocated() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(is_translocated_dir))
        .unwrap_or(false)
}

/// The `.app` folder when `dir` is the `Contents/MacOS` of an app bundle.
fn app_bundle(dir: &Path) -> Option<&Path> {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let contents = dir.parent();
    let app = contents.and_then(Path::parent)?;
    (name(dir).as_deref() == Some("MacOS")
        && contents.and_then(name).as_deref() == Some("Contents")
        && name(app).is_some_and(|n| n.len() > ".app".len() && n.ends_with(".app")))
    .then_some(app)
}

/// The directory containing the app, for a program in `dir`: `dir` itself,
/// except inside a macOS app bundle (`<name>.app/Contents/MacOS`), where it
/// is the directory containing the `.app`.
pub fn outside_app_bundle(dir: &Path) -> PathBuf {
    if let Some(app) = app_bundle(dir)
        && let Some(outside) = app.parent()
    {
        return if outside.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            outside.to_path_buf()
        };
    }
    dir.to_path_buf()
}

/// The config next to the CLI (the only config location); `None` without a
/// CLI. The CLI is never inside an app bundle, so its folder is used as is.
pub fn config_path() -> Option<PathBuf> {
    let cli_dir = sidecar_path()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    crate::probe::config_path(cli_dir.as_deref())
}

/// What the startup migration of an old-layout config did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Migration {
    /// No config file, or it already has `config_version = 2`.
    NotNeeded,
    /// `deew --migrate-config` succeeded; its message.
    Done(String),
    /// The CLI is missing or failed; the old layout is read-only then.
    Failed(String),
}

impl Migration {
    /// A line for the startup log, `None` when nothing was needed.
    pub fn message(&self) -> Option<String> {
        match self {
            Migration::NotNeeded => None,
            Migration::Done(m) => Some(format!("config.toml migrated to the new layout: {m}")),
            Migration::Failed(m) => Some(format!(
                "config.toml could not be migrated to the new layout ({m}); reading the old layout, settings cannot be saved until deew updates it"
            )),
        }
    }
}

/// Runs `cli --migrate-config` when `config` exists and has no
/// `config_version = 2`. `cli` is the deew CLI (the one that owns `config`).
pub fn migrate_config_with(cli: Result<&Path, &str>, config: &Path) -> Migration {
    let Ok(text) = std::fs::read_to_string(config) else {
        return Migration::NotNeeded;
    };
    if crate::settings::is_v2(&text) {
        return Migration::NotNeeded;
    }
    let program = match cli {
        Ok(program) => program,
        Err(e) => return Migration::Failed(format!("no deew CLI: {e}")),
    };
    let mut command = std::process::Command::new(program);
    command
        .arg("--migrate-config")
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    match command.output() {
        Err(e) => Migration::Failed(format!("failed to run the deew CLI: {e}")),
        Ok(output) if output.status.success() => {
            let out = String::from_utf8_lossy(&output.stdout);
            let line = out.lines().map(str::trim).find(|l| !l.is_empty());
            Migration::Done(line.unwrap_or("updated").to_string())
        }
        Ok(output) => {
            let first = |bytes: &[u8]| {
                String::from_utf8_lossy(bytes)
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .map(|l| l.strip_prefix("ERROR: ").unwrap_or(l).to_string())
            };
            let line = first(&output.stderr).or_else(|| first(&output.stdout));
            Migration::Failed(match line {
                Some(line) => line,
                None => format!("deew --migrate-config exited with {}", output.status),
            })
        }
    }
}

/// Migrates the config next to the CLI (see [`migrate_config_with`]).
pub fn migrate_config() -> Migration {
    match config_path() {
        Some(config) => migrate_config_at(&config),
        None => Migration::NotNeeded,
    }
}

/// Migrates the given config file with the CLI of this app.
pub fn migrate_config_at(config: &Path) -> Migration {
    let cli = sidecar_path();
    migrate_config_with(cli.as_deref().map_err(String::as_str), config)
}

/// Parses the output of `deew -v` (`deew X.Y.Z`, or `deew     X.Y.Z  /path`)
/// into the version.
pub fn parse_cli_version(stdout: &str) -> Option<String> {
    stdout.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("deew")?;
        // "deew" must be followed by whitespace, not be the start of a word
        rest.starts_with(char::is_whitespace).then_some(())?;
        let version = rest.split_whitespace().next()?;
        version
            .starts_with(|c: char| c.is_ascii_digit())
            .then(|| version.to_string())
    })
}

/// The version of the deew CLI found next to the running executable
/// (`deew -v`). Blocks while the CLI runs.
pub fn cli_version() -> Result<String, String> {
    let mut command = std::process::Command::new(sidecar_path()?);
    command
        .arg("-v")
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|e| format!("failed to run the deew CLI: {e}"))?;
    parse_cli_version(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| "unexpected output of `deew -v`".to_string())
}

/// The `[defaults.bitrates]` of the config next to the CLI (key -> kbps).
/// Empty when there is no CLI, config or table: nothing the UI has to show.
pub fn default_bitrates() -> std::collections::BTreeMap<String, i64> {
    crate::probe::default_bitrates(config_path().as_deref())
}

/// The GUI settings of the config next to the CLI (defaults when missing).
pub fn gui_settings() -> SettingsView {
    let config = config_path();
    SettingsView::new(crate::settings::load(config.as_deref()), config.as_deref())
}

/// Saves the GUI settings into the config next to the CLI.
pub fn save_gui_settings(settings: &GuiSettings) -> Result<(), String> {
    crate::settings::save(config_path().as_deref(), settings)
}

/// Saves only `gui_web.theme` into the config next to the CLI.
pub fn save_gui_theme(theme: crate::settings::ThemeMode) -> Result<(), String> {
    crate::settings::save_theme(config_path().as_deref(), theme)
}

/// Saves only `gui_web.window_size` into the config next to the CLI.
pub fn save_window_size(size: crate::settings::WindowSize) -> Result<(), String> {
    crate::settings::save_window_size(config_path().as_deref(), size)
}

/// Probes the inputs by asking the deew CLI next to this program
/// (`deew --probe-json`), so the answer is exactly what deew will do:
/// folders and patterns are expanded, the ffprobe is the one deew uses.
/// `track_index` is the `-ti` text, omitted when empty.
pub fn probe_inputs(
    inputs: &[String],
    track_index: &str,
) -> Result<crate::probe::ProbeResult, String> {
    let mut command = std::process::Command::new(sidecar_path()?);
    command.arg("--probe-json");
    if !track_index.trim().is_empty() {
        command.arg("-ti").arg(track_index.trim());
    }
    command
        .arg("-i")
        .args(inputs)
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The release GUI has no console; do not flash one for deew.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|e| format!("failed to run the deew CLI: {e}"))?;
    crate::probe::parse_probe_json(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn fake_cli(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("deew");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn migration_runs_the_cli() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.toml");
        std::fs::write(&config, "[gui]\n").unwrap();
        let ok = fake_cli(
            dir.path(),
            "[ \"$1\" = --migrate-config ] || exit 9\necho 'config.toml updated'",
        );
        assert_eq!(
            migrate_config_with(Ok(&ok), &config),
            Migration::Done("config.toml updated".into())
        );
        let bad = fake_cli(dir.path(), "echo 'cannot write' >&2\nexit 1");
        assert_eq!(
            migrate_config_with(Ok(&bad), &config),
            Migration::Failed("cannot write".into())
        );
        let silent = fake_cli(dir.path(), "exit 3");
        assert!(matches!(
            migrate_config_with(Ok(&silent), &config),
            Migration::Failed(m) if m.contains("exited")
        ));
    }
}
