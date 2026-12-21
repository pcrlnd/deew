//! `-u [all]`: update deew, and deew-gui and deew-web next to it, from the
//! latest GitHub release (`all` also installs the missing ones).

use crate::error::{error_line, escape};
use crate::get_tools::{
    Arch, Archive, Asset, Checksum, DOWNLOAD_SHARE, Os, Plan, Platform, Release, Row, Status,
    TempFile, agent, check_interrupt, fetch_archive, get_text, hex, is_sha256, latest_release,
    make_executable, with_live_rows,
};
use crate::info::Date;
use crate::markup::color_enabled;
use crate::rprintln;
use crate::tools::Version;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

const REPO: &str = "pcrlnd/deew";
const RELEASES_URL: &str = "https://github.com/pcrlnd/deew/releases/latest";
/// The executable of the app bundle: it has to exist in a good extraction.
const APP_BINARY: &str = "Contents/MacOS/deew-gui";

// --- components and platform names ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Comp {
    Deew,
    Gui,
    Web,
}

impl Comp {
    fn name(self) -> &'static str {
        match self {
            Comp::Deew => "deew",
            Comp::Gui => "deew-gui",
            Comp::Web => "deew-web",
        }
    }
}

/// The asset names of a platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Names {
    deew: &'static str,
    gui: &'static str,
    web: &'static str,
    /// macOS: the GUI is a zipped `deew-gui.app`, deew and deew-web are
    /// zipped bare binaries named `deew` and `deew-web` inside.
    app: bool,
}

fn platform_names(platform: Platform) -> Option<Names> {
    match (platform.os, platform.arch) {
        (Os::Linux, Arch::X86_64) => Some(Names {
            deew: "deew",
            gui: "deew-gui",
            web: "deew-web",
            app: false,
        }),
        (Os::Windows, Arch::X86_64) => Some(Names {
            deew: "deew.exe",
            gui: "deew-gui.exe",
            web: "deew-web.exe",
            app: false,
        }),
        (Os::Darwin, Arch::X86_64 | Arch::Aarch64) => Some(Names {
            deew: "deew-macos.zip",
            gui: "deew-gui-macos.zip",
            web: "deew-web-macos.zip",
            app: true,
        }),
        _ => None,
    }
}

impl Names {
    /// The name of the release asset.
    fn asset(&self, comp: Comp) -> &'static str {
        match comp {
            Comp::Deew => self.deew,
            Comp::Gui => self.gui,
            Comp::Web => self.web,
        }
    }

    /// The name in the executable folder: the asset name, except on macOS
    /// where the assets are zips (the app or the binary extracted from it).
    fn local(&self, comp: Comp) -> &'static str {
        match (self.app, comp) {
            (true, Comp::Deew) => "deew",
            (true, Comp::Gui) => "deew-gui.app",
            (true, Comp::Web) => "deew-web",
            _ => self.asset(comp),
        }
    }

    /// The asset is a zip holding a single bare binary (macOS deew, deew-web).
    fn zipped(&self, comp: Comp) -> bool {
        self.app && comp != Comp::Gui
    }
}

/// The folder the tools live in: next to the executable.
fn install_dir(exe: &Path) -> Option<PathBuf> {
    exe.parent().map(Path::to_path_buf)
}

// --- leftovers ---

/// Names of the files the swap leaves behind.
const LEFTOVER_FILES: &[&str] = &[
    "deew.old",
    "deew-gui.old",
    "deew-web.old",
    "deew.exe.old",
    "deew-gui.exe.old",
    "deew-web.exe.old",
    "deew-macos.old",
    "deew-gui-macos.old",
    "deew-web-macos.old",
];

/// Delete what a previous update left behind in `dir`. Silent, best effort.
fn remove_leftovers(dir: &Path) {
    for name in LEFTOVER_FILES {
        let _ = std::fs::remove_file(dir.join(name));
    }
    let _ = std::fs::remove_dir_all(dir.join("deew-gui.app.old"));
}

/// Delete a leftover `deew-gui.app.old` in an Applications folder (only that
/// exact name). Silent, best effort.
fn remove_app_leftover(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.join("deew-gui.app.old"));
}

/// Startup cleanup of the leftovers of the last update.
pub fn cleanup_leftovers() {
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| install_dir(&e)) {
        remove_leftovers(&dir);
    }
    let dirs = AppDirs::current();
    remove_app_leftover(&dirs.system);
    if let Some(user) = &dirs.user {
        remove_app_leftover(user);
    }
}

// --- where the macOS app lives ---

/// The macOS folders that can hold `deew-gui.app` besides the deew folder.
/// Empty (and unused) on the other systems.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AppDirs {
    /// `/Applications`.
    system: PathBuf,
    /// `~/Applications`.
    user: Option<PathBuf>,
    /// `~/Library/Application Support/deew`.
    support: Option<PathBuf>,
}

impl AppDirs {
    fn current() -> AppDirs {
        let home = if cfg!(target_os = "macos") {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|h| h.is_absolute())
        } else {
            None
        };
        AppDirs {
            system: PathBuf::from("/Applications"),
            user: home.as_ref().map(|h| h.join("Applications")),
            support: home.map(|h| h.join("Library/Application Support/deew")),
        }
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The folder holding `deew-gui.app`, or where `-u all` installs it. Only
/// the macOS app moves; everything else lives in `exe_dir`.
fn gui_dir(
    names: &Names,
    exe_dir: &Path,
    dirs: &AppDirs,
    writable: &dyn Fn(&Path) -> bool,
) -> PathBuf {
    if !names.app {
        return exe_dir.to_path_buf();
    }
    // the portable folder wins, with the bare binary of the old releases
    if exe_dir.join("deew-gui.app").is_dir() || exe_dir.join("deew-gui-macos").is_file() {
        return exe_dir.to_path_buf();
    }
    for dir in std::iter::once(&dirs.system).chain(dirs.user.as_ref()) {
        if dir.join("deew-gui.app").is_dir() {
            return dir.clone();
        }
    }
    // missing: install next to deew, or in Applications when deew lives in
    // Application Support
    let in_support = dirs
        .support
        .as_deref()
        .is_some_and(|s| same_dir(exe_dir, s));
    if in_support {
        if writable(&dirs.system) {
            return dirs.system.clone();
        }
        if let Some(user) = &dirs.user {
            return user.clone();
        }
    }
    exe_dir.to_path_buf()
}

// --- local state ---

#[derive(Debug, PartialEq, Eq)]
enum Local {
    Missing,
    /// A bare binary, or the running deew. For deew-gui and deew-web, the
    /// version found in the file's marker, when there is one.
    Binary(Option<String>),
    /// `deew-gui.app` with its version, when it could be read.
    App(Option<String>),
    /// The bare `deew-gui-macos` of the old releases.
    OldBare,
}

/// `CFBundleShortVersionString` out of the text of an `Info.plist`.
fn plist_version(text: &str) -> Option<String> {
    let rest = text.split_once("<key>CFBundleShortVersionString</key>")?.1;
    let rest = rest.split_once("<string>")?.1;
    let version = rest.split_once("</string>")?.0.trim();
    (!version.is_empty()).then(|| version.to_string())
}

fn local_state(names: &Names, comp: Comp, dir: &Path) -> Local {
    let local = dir.join(names.local(comp));
    if comp == Comp::Gui && names.app {
        if local.is_dir() {
            let plist = std::fs::read_to_string(local.join("Contents/Info.plist")).ok();
            return Local::App(plist.as_deref().and_then(plist_version));
        }
        if dir.join("deew-gui-macos").is_file() {
            return Local::OldBare;
        }
        return Local::Missing;
    }
    if comp == Comp::Web && names.zipped(comp) && !local.is_file() {
        // the bare `deew-web-macos` of the old releases
        let legacy = dir.join("deew-web-macos");
        if legacy.is_file() {
            return Local::Binary(binary_marker_version(&legacy, comp));
        }
    }
    if local.is_file() {
        Local::Binary(match comp {
            Comp::Deew => None,
            _ => binary_marker_version(&local, comp),
        })
    } else {
        Local::Missing
    }
}

/// deew-gui and deew-web as `-v` shows them: the version (as far as it can be
/// read without running them) and where they are. Not installed: `NotFound`
/// and no path.
pub(crate) fn installed_apps(exe_dir: &Path) -> [(Version, Option<String>); 2] {
    installed_apps_in(
        platform_names(Platform::current()),
        exe_dir,
        &AppDirs::current(),
    )
}

fn installed_apps_in(
    names: Option<Names>,
    exe_dir: &Path,
    dirs: &AppDirs,
) -> [(Version, Option<String>); 2] {
    let Some(names) = names else {
        return [(Version::NotFound, None), (Version::NotFound, None)];
    };
    let dir = gui_dir(&names, exe_dir, dirs, &|_| false);
    [Comp::Gui, Comp::Web].map(|comp| {
        let folder = if comp == Comp::Gui { &dir } else { exe_dir };
        let path = |name: &str| Some(folder.join(name).to_string_lossy().into_owned());
        // a legacy `deew-web-macos` stands in for the missing `deew-web`
        let file =
            if comp == Comp::Web && names.zipped(comp) && !folder.join(names.local(comp)).is_file()
            {
                "deew-web-macos"
            } else {
                names.local(comp)
            };
        match local_state(&names, comp, folder) {
            Local::Missing => (Version::NotFound, None),
            Local::Binary(Some(v)) | Local::App(Some(v)) => (Version::Found(v), path(file)),
            Local::Binary(None) | Local::App(None) => (Version::CouldntParse, path(file)),
            Local::OldBare => (Version::CouldntParse, path("deew-gui-macos")),
        }
    })
}

/// The version a deew-gui / deew-web binary carries in its `VERSION_MARK`
/// (`\0deew-gui-version=1.0.1\0`). The file is only read, never run.
fn binary_marker_version(path: &Path, comp: Comp) -> Option<String> {
    let prefix: &[u8] = match comp {
        Comp::Gui => b"\0deew-gui-version=",
        Comp::Web => b"\0deew-web-version=",
        Comp::Deew => return None,
    };
    scan_marker(File::open(path).ok()?, prefix, 256 * 1024)
}

/// Scans `reader` for `prefix` followed by a version and a NUL byte, in chunks
/// of `chunk` bytes (a marker may span two of them).
fn scan_marker(mut reader: impl Read, prefix: &[u8], chunk: usize) -> Option<String> {
    const MAX_VERSION: usize = 64;
    let mut buf: Vec<u8> = Vec::new();
    let mut block = vec![0u8; chunk];
    loop {
        let n = reader.read(&mut block).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&block[..n]);
        if let Some(pos) = buf.windows(prefix.len()).position(|w| w == prefix) {
            let rest = &buf[pos + prefix.len()..];
            if let Some(end) = rest.iter().position(|&b| b == 0) {
                let version = std::str::from_utf8(&rest[..end]).ok()?.trim();
                return (!version.is_empty()).then(|| version.to_string());
            }
            if rest.len() > MAX_VERSION {
                return None;
            }
            // the version continues in the next chunk
            buf.drain(..pos);
        } else {
            let keep = prefix.len() - 1;
            if buf.len() > keep {
                buf.drain(..buf.len() - keep);
            }
        }
    }
}

fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(hex(&hasher.finalize()));
        }
        hasher.update(&buf[..n]);
    }
}

// --- plan ---

/// The versions of the latest release (`versions.json`), if it has them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Versions {
    pub(crate) deew: Option<String>,
    gui: Option<String>,
    web: Option<String>,
}

pub(crate) fn parse_versions(text: &str) -> Option<Versions> {
    let json: serde_json::Value = serde_json::from_str(text).ok()?;
    let get = |key: &str| json.get(key)?.as_str().map(str::to_string);
    Some(Versions {
        deew: get("deew"),
        gui: get("deew-gui"),
        web: get("deew-web"),
    })
}

impl Versions {
    fn of(&self, comp: Comp) -> Option<&str> {
        match comp {
            Comp::Deew => self.deew.as_deref(),
            Comp::Gui => self.gui.as_deref(),
            Comp::Web => self.web.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Update,
    Install,
    UpToDate,
    /// Not installed, and `all` was not given.
    Skip,
    /// The release has no (verifiable) asset for it.
    Unavailable,
    /// The local version is newer than the release: never downgraded.
    Newer,
}

impl Action {
    fn text(self) -> &'static str {
        match self {
            Action::Update => "update",
            Action::Install => "install",
            Action::UpToDate => "up to date",
            Action::Skip => "skipped (-u all installs it)",
            Action::Unavailable => "not in the release",
            Action::Newer => "newer than the release",
        }
    }

    fn color(self) -> &'static str {
        match self {
            Action::Update | Action::Install => "bold yellow",
            Action::UpToDate => "green",
            Action::Skip | Action::Newer => "not bold white",
            Action::Unavailable => "red",
        }
    }

    fn todo(self) -> bool {
        matches!(self, Action::Update | Action::Install)
    }
}

#[derive(Debug, Clone)]
struct Item {
    comp: Comp,
    /// The folder, when it isn't the deew folder.
    place: Option<PathBuf>,
    current: String,
    latest: String,
    action: Action,
    /// The asset to download for an update or install.
    asset: Option<Asset>,
    /// The old bare macOS GUI, deleted after the app is in place.
    remove_after: Option<PathBuf>,
}

/// What `make_plan` needs to know about the machine and the release.
struct Context<'a> {
    names: Names,
    dir: &'a Path,
    /// The folder of `deew-gui.app` (`dir` unless it is in Applications).
    gui_dir: &'a Path,
    /// The running executable.
    exe: &'a Path,
    /// The version of the running deew.
    deew_version: &'a str,
    all: bool,
    tag: &'a str,
    assets: &'a [Asset],
    versions: &'a Versions,
}

/// The SHA256 GitHub computed for an asset.
fn asset_digest(asset: &Asset) -> Option<String> {
    asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|h| is_sha256(h))
        .map(str::to_ascii_lowercase)
}

/// A dotted numeric version (`5.5.4`, `v1.0`) as numbers.
fn parse_version(text: &str) -> Option<Vec<u64>> {
    let text = text.trim().trim_start_matches('v');
    text.split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect()
}

/// How `have` compares to `want`; `None` unless both are known and parse.
fn compare_versions(have: Option<&str>, want: Option<&str>) -> Option<Ordering> {
    let (mut a, mut b) = (parse_version(have?)?, parse_version(want?)?);
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    Some(a.cmp(&b))
}

/// The changelog sections of one component (`gui`: `# deew-gui/web`, else
/// `# deew`) with `from < version <= to` (`from` None: only `to`), at most
/// `cap` of the newest, oldest first, and how many older ones were left out.
fn changes_between<'a>(
    content: &'a str,
    gui: bool,
    from: Option<&str>,
    to: &str,
    cap: usize,
) -> (Vec<&'a str>, usize) {
    let prefix = if gui { "# deew-gui/web " } else { "# deew " };
    // the file is newest first
    let mut found: Vec<&str> = content
        .split("\n\n")
        .map(str::trim)
        .filter(|section| {
            let Some(rest) = section.strip_prefix(prefix) else {
                return false;
            };
            let version = rest
                .split_whitespace()
                .next()
                .map(|v| v.trim_end_matches(':'));
            if compare_versions(version, Some(to)).is_none_or(|o| o == Ordering::Greater) {
                return false;
            }
            match from {
                Some(from) => compare_versions(version, Some(from)) == Some(Ordering::Greater),
                None => compare_versions(version, Some(to)) == Some(Ordering::Equal),
            }
        })
        .collect();
    let omitted = found.len().saturating_sub(cap);
    found.truncate(cap);
    found.reverse();
    (found, omitted)
}

/// Markup lines for one component block (empty when there is nothing).
fn changes_block(
    content: &str,
    gui: bool,
    from: Option<&str>,
    to: &str,
    width: usize,
    today: Date,
) -> Vec<String> {
    let (sections, omitted) = changes_between(content, gui, from, to, 5);
    if sections.is_empty() {
        return Vec::new();
    }
    let name = if gui { "deew-gui/web" } else { "deew" };
    let color = if gui { "magenta" } else { "cyan" };
    let versions = match from {
        Some(from) => format!("{from} → {to}"),
        None => to.to_string(),
    };
    let mut lines = vec![format!(
        "[bold]Changes in [/bold][bold {color}]{name}[/bold {color}][bold] {versions}:[/bold]"
    )];
    lines.extend(crate::info::paragraphs_wrapped(
        &sections,
        width,
        Some(today),
    ));
    if omitted > 0 {
        lines.push(String::new());
        lines.push(format!(
            "[color(240)]… and {omitted} older {name} versions{}[/color(240)]",
            if gui { "" } else { " (see -cl)" }
        ));
    }
    lines
}

/// What changed between the installed and the latest versions of what is
/// going to be updated; empty when the changelog can't be fetched.
fn changes_lines(items: &[Item]) -> Vec<String> {
    let todo = |comps: &[Comp]| -> Vec<&Item> {
        items
            .iter()
            .filter(|i| comps.contains(&i.comp) && i.action.todo())
            .collect()
    };
    let cli = todo(&[Comp::Deew]);
    let gui = todo(&[Comp::Gui, Comp::Web]);
    if cli.is_empty() && gui.is_empty() {
        return Vec::new();
    }
    let Ok(content) = crate::info::fetch_changelog() else {
        return Vec::new();
    };
    let width = crate::info::changelog_width_now();
    render_changes(&content, &cli, &gui, width, crate::info::today_utc())
}

fn render_changes(
    content: &str,
    cli: &[&Item],
    gui: &[&Item],
    width: usize,
    today: Date,
) -> Vec<String> {
    let mut blocks = Vec::new();
    if let Some(item) = cli.first() {
        blocks.push(changes_block(
            content,
            false,
            Some(&item.current),
            &item.latest,
            width,
            today,
        ));
    }
    if let Some(latest) = gui
        .iter()
        .map(|i| i.latest.as_str())
        .max_by(|a, b| compare_versions(Some(a), Some(b)).unwrap_or(Ordering::Equal))
    {
        let from = gui
            .iter()
            .filter(|i| parse_version(&i.current).is_some())
            .min_by(|a, b| {
                compare_versions(Some(&a.current), Some(&b.current)).unwrap_or(Ordering::Equal)
            })
            .map(|i| i.current.as_str());
        blocks.push(changes_block(content, true, from, latest, width, today));
    }
    let mut lines: Vec<String> = Vec::new();
    for block in blocks.into_iter().filter(|b| !b.is_empty()) {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.extend(block);
    }
    lines
}

fn make_plan(cx: &Context) -> Vec<Item> {
    let tag = cx.tag.trim_start_matches('v');
    // GUI-only releases get a new tag but keep the CLI version: versions.json decides
    let deew_latest = cx.versions.of(Comp::Deew).unwrap_or(tag);
    [Comp::Deew, Comp::Gui, Comp::Web]
        .into_iter()
        .map(|comp| {
            let latest = match comp {
                Comp::Deew => deew_latest.to_string(),
                _ => cx.versions.of(comp).unwrap_or("?").to_string(),
            };
            let asset = cx
                .assets
                .iter()
                .find(|a| a.name == cx.names.asset(comp))
                .cloned();
            let dir = if comp == Comp::Gui {
                cx.gui_dir
            } else {
                cx.dir
            };
            let local = if comp == Comp::Deew {
                Local::Binary(None)
            } else {
                local_state(&cx.names, comp, dir)
            };
            let local_path = if comp == Comp::Deew {
                cx.exe.to_path_buf()
            } else {
                dir.join(cx.names.local(comp))
            };
            // a bare binary without a marker (older builds) that is byte for
            // byte the release asset is the release's version
            // (not for a zipped asset: the file is not the asset)
            let by_asset = match (&local, comp, &asset) {
                _ if cx.names.zipped(comp) => None,
                (Local::Binary(None), Comp::Gui | Comp::Web, Some(a)) => asset_digest(a)
                    .filter(|d| sha256_file(&local_path).ok().as_ref() == Some(d))
                    .and_then(|_| cx.versions.of(comp).map(str::to_string)),
                _ => None,
            };
            let known = match &local {
                Local::App(v) => v.clone(),
                Local::Binary(v) if comp != Comp::Deew => v.clone().or(by_asset),
                _ => None,
            };
            let mut item = Item {
                comp,
                place: (dir != cx.dir).then(|| dir.to_path_buf()),
                current: match &local {
                    Local::Missing => "missing".to_string(),
                    _ if comp == Comp::Deew => cx.deew_version.to_string(),
                    _ => known.clone().unwrap_or_else(|| "unknown".to_string()),
                },
                latest,
                action: Action::UpToDate,
                asset: None,
                remove_after: None,
            };
            if local == Local::Missing && !cx.all {
                item.action = Action::Skip;
                return item;
            }
            let Some(asset) = asset.filter(|a| asset_digest(a).is_some()) else {
                item.action = Action::Unavailable;
                return item;
            };
            // the local version, when known
            let have = if comp == Comp::Deew {
                Some(cx.deew_version)
            } else {
                known.as_deref()
            };
            let want = if comp == Comp::Deew {
                Some(deew_latest)
            } else {
                cx.versions.of(comp)
            };
            let by_digest = || {
                if sha256_file(&local_path).ok() == asset_digest(&asset) {
                    Action::UpToDate
                } else {
                    Action::Update
                }
            };
            item.action = match &local {
                Local::Missing => Action::Install,
                Local::OldBare => Action::Update,
                _ => match compare_versions(have, want) {
                    Some(Ordering::Less) => Action::Update,
                    Some(Ordering::Equal) => Action::UpToDate,
                    Some(Ordering::Greater) => Action::Newer,
                    // an app of unknown version is outdated; a bare file is
                    // judged by its digest
                    None if matches!(local, Local::App(_)) => Action::Update,
                    None if cx.names.zipped(comp) => Action::Update,
                    None => by_digest(),
                },
            };
            if local == Local::OldBare {
                item.remove_after = Some(dir.join("deew-gui-macos"));
            }
            if item.action.todo() {
                item.asset = Some(asset);
            }
            item
        })
        .collect()
}

// --- staging: download and verify ---

/// A folder that is removed when dropped, unless it was renamed into place.
struct DirGuard {
    path: PathBuf,
}

impl Drop for DirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl Item {
    /// The name in the table, with the folder when it isn't the deew folder.
    fn label(&self) -> String {
        match &self.place {
            Some(place) => format!("{} ({})", self.comp.name(), place.display()),
            None => self.comp.name().to_string(),
        }
    }
}

/// A downloaded, verified file or app next to its destination.
enum Staged {
    Bare { new: TempFile, dest: PathBuf },
    App { new: DirGuard, dest: PathBuf },
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name: OsString = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: Option<u32>) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    match mode {
        Some(mode) => std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o777)),
        None => Ok(()),
    }
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: Option<u32>) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn make_symlink(link: &str, path: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(link, path)
}

#[cfg(not(unix))]
fn make_symlink(_link: &str, _path: &Path) -> io::Result<()> {
    Err(io::Error::other("symlinks are not supported here"))
}

/// Unpack a zipped app: the top folder (`deew-gui.app/`) of the archive
/// becomes `dest`. File modes, folders and symlinks are kept.
fn extract_app(zip_path: &Path, dest: &Path, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(io::BufReader::new(file))
        .map_err(|e| format!("cannot read the archive: {e}"))?;
    let mut total = 0u64;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index_raw(i) {
            total += entry.size();
        }
    }
    std::fs::create_dir_all(dest).map_err(|e| format!("cannot create {}: {e}", dest.display()))?;
    let mut done = 0u64;
    for i in 0..archive.len() {
        check_interrupt()?;
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(path) = entry.enclosed_name() else {
            return Err(format!(
                "unsafe path in the archive: {}",
                entry.name().unwrap_or_default()
            ));
        };
        let mut parts = path.components();
        // the top folder; anything outside of an .app is not part of it
        let top_is_app = matches!(parts.next(), Some(Component::Normal(top))
            if Path::new(top).extension().is_some_and(|e| e.eq_ignore_ascii_case("app")));
        if !top_is_app {
            continue;
        }
        let rel: PathBuf = parts.collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dest.join(&rel);
        let fail = |e: io::Error| format!("cannot write {}: {e}", target.display());
        let mode = entry.unix_mode();
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(fail)?;
            set_mode(&target, mode.map(|m| m | 0o700)).map_err(fail)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(fail)?;
        }
        if entry.is_symlink() {
            let mut link = String::new();
            entry
                .read_to_string(&mut link)
                .map_err(|e| format!("cannot read the archive: {e}"))?;
            if Path::new(&link).is_absolute() {
                return Err(format!("unsafe symlink in the archive: {link}"));
            }
            make_symlink(&link, &target).map_err(fail)?;
        } else {
            let mut out = File::create(&target).map_err(fail)?;
            io::copy(&mut entry, &mut out).map_err(fail)?;
            drop(out);
            set_mode(&target, Some(mode.unwrap_or(0o644))).map_err(fail)?;
        }
        done += entry.size();
        progress(done, total);
    }
    if !dest.join(APP_BINARY).is_file() {
        return Err(format!("{APP_BINARY} is missing from the archive"));
    }
    Ok(())
}

/// Unpack the regular file `name` of a zip to `out`.
fn extract_binary(zip_path: &Path, name: &str, out: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(io::BufReader::new(file))
        .map_err(|e| format!("cannot read the archive: {e}"))?;
    for i in 0..archive.len() {
        check_interrupt()?;
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir()
            || entry.is_symlink()
            || entry.enclosed_name() != Some(PathBuf::from(name))
        {
            continue;
        }
        let fail = |e: io::Error| format!("cannot write {}: {e}", out.display());
        let mut file = File::create(out).map_err(fail)?;
        io::copy(&mut entry, &mut file).map_err(fail)?;
        return Ok(());
    }
    Err(format!("{name} is missing from the archive"))
}

/// Download the asset of `item` next to its destination and verify it.
fn stage(
    agent: &ureq::Agent,
    dir: &Path,
    gui_dir: &Path,
    names: &Names,
    item: &Item,
    row: &Row,
) -> Result<Staged, String> {
    let dir = if item.comp == Comp::Gui { gui_dir } else { dir };
    let asset = item.asset.as_ref().ok_or("nothing to download")?;
    let digest = asset_digest(asset).ok_or("the release has no checksum for it")?;
    let plan = Plan {
        url: asset.url.clone(),
        archive: Archive::Zip,
        checksum: Checksum::Known(digest),
    };
    let progress = |done: u64, total: Option<u64>| row.progress(Status::Downloading, done, total);
    let dest = dir.join(names.local(item.comp));
    if names.zipped(item.comp) {
        let zip = TempFile::new(dir, item.comp.name(), "zip");
        fetch_archive(agent, &plan, &zip.path, &progress)?;
        row.set(Status::Unpacking, Some(DOWNLOAD_SHARE));
        let new = TempFile::at(with_suffix(&dest, ".new"));
        extract_binary(&zip.path, names.local(item.comp), &new.path)?;
        make_executable(&new.path)
            .map_err(|e| format!("cannot write {}: {e}", new.path.display()))?;
        return Ok(Staged::Bare { new, dest });
    }
    if item.comp == Comp::Gui && names.app {
        let zip = TempFile::new(dir, "deew-gui", "zip");
        fetch_archive(agent, &plan, &zip.path, &progress)?;
        row.set(Status::Unpacking, Some(DOWNLOAD_SHARE));
        let new = DirGuard {
            path: with_suffix(&dest, ".new"),
        };
        let _ = std::fs::remove_dir_all(&new.path);
        extract_app(&zip.path, &new.path, &|done, total| {
            row.progress(Status::Unpacking, done, Some(total));
        })?;
        return Ok(Staged::App { new, dest });
    }
    let new = TempFile::at(with_suffix(&dest, ".new"));
    fetch_archive(agent, &plan, &new.path, &progress)?;
    make_executable(&new.path).map_err(|e| format!("cannot write {}: {e}", new.path.display()))?;
    Ok(Staged::Bare { new, dest })
}

// --- swap ---

/// Put `new` in place of `dest`. With `keep_old` (Windows, where a running
/// executable can be renamed but not replaced) the old file is renamed to
/// `<dest>.old` first and renamed back when the second rename fails.
fn swap_file(dest: &Path, new: &Path, keep_old: bool) -> Result<(), String> {
    let fail = |e: io::Error| format!("cannot replace {}: {e}", dest.display());
    if !keep_old || !dest.exists() {
        return std::fs::rename(new, dest).map_err(fail);
    }
    let old = with_suffix(dest, ".old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(dest, &old).map_err(fail)?;
    if let Err(e) = std::fs::rename(new, dest) {
        // never leave the tool missing
        let _ = std::fs::rename(&old, dest);
        return Err(fail(e));
    }
    Ok(())
}

/// Put the app `new` in place of `dest`: the old one is renamed to
/// `<dest>.old`, renamed back on failure and removed when all went well.
fn swap_app(dest: &Path, new: &Path) -> Result<(), String> {
    let fail = |e: io::Error| format!("cannot replace {}: {e}", dest.display());
    if !dest.exists() {
        return std::fs::rename(new, dest).map_err(fail);
    }
    let old = with_suffix(dest, ".old");
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(dest, &old).map_err(fail)?;
    if let Err(e) = std::fs::rename(new, dest) {
        let _ = std::fs::rename(&old, dest);
        return Err(fail(e));
    }
    // a failure here is cleaned up at the next start
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

fn install(staged: &Staged) -> Result<(), String> {
    match staged {
        Staged::Bare { new, dest } => swap_file(dest, &new.path, cfg!(windows)),
        Staged::App { new, dest } => swap_app(dest, &new.path),
    }
}

// --- the command ---

/// The macOS binaries of the old releases were `deew-macos` and
/// `deew-web-macos`: rename them to `deew` and `deew-web` and leave the old
/// name as a symlink. Returns true when `deew-macos` was renamed.
#[cfg(unix)]
fn migrate_macos_names(dir: &Path) -> bool {
    let mut deew_renamed = false;
    for (old, new) in [("deew-macos", "deew"), ("deew-web-macos", "deew-web")] {
        let (old_path, new_path) = (dir.join(old), dir.join(new));
        let is_file = std::fs::symlink_metadata(&old_path).is_ok_and(|m| m.file_type().is_file());
        if !is_file || std::fs::symlink_metadata(&new_path).is_ok() {
            continue;
        }
        let result = std::fs::rename(&old_path, &new_path).and_then(|()| {
            make_symlink(new, &old_path)?;
            Ok(())
        });
        match result {
            Ok(()) => {
                rprintln!("Renamed {old} to {new} ({old} now links to it)");
                deew_renamed |= old == "deew-macos";
            }
            Err(e) => rprintln!(
                "[bold yellow]Warning:[/bold yellow] cannot rename {old} to {new}: {}",
                escape(&e.to_string())
            ),
        }
    }
    deew_renamed
}

/// Fail unless files can be created in `dir`.
fn check_writable(dir: &Path) -> Result<(), String> {
    check_writable_with(
        dir,
        &format!(
            "Run deew as administrator (sudo), or download the new version from {RELEASES_URL}"
        ),
    )
}

/// Fail unless files can be created in `dir`; `advice` follows the error.
fn check_writable_with(dir: &Path, advice: &str) -> Result<(), String> {
    let probe = dir.join(format!(".deew-update-probe-{}", std::process::id()));
    match File::create(&probe) {
        Ok(file) => {
            drop(file);
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(format!("cannot write to {}: {e}. {advice}", dir.display())),
    }
}

fn fetch_versions(agent: &ureq::Agent, assets: &[Asset]) -> Versions {
    assets
        .iter()
        .find(|a| a.name == "versions.json")
        .and_then(|a| get_text(agent, &a.url).ok())
        .and_then(|text| parse_versions(&text))
        .unwrap_or_default()
}

/// The table of the plan as markup.
fn table_lines(items: &[Item], color: bool) -> Vec<String> {
    let width = |f: &dyn Fn(&Item) -> usize, header: &str| {
        items.iter().map(f).chain([header.len()]).max().unwrap_or(0)
    };
    let (w0, w1, w2) = (
        width(&|i| i.label().len(), "component"),
        width(&|i| i.current.len(), "current"),
        width(&|i| i.latest.len(), "latest"),
    );
    let sep = if color {
        " [color(240)]│[/color(240)] "
    } else {
        " │ "
    };
    let mut lines = vec![format!(
        "[bold white]{:<w0$}[/bold white]{sep}[bold white]{:<w1$}[/bold white]{sep}[bold white]{:<w2$}[/bold white]{sep}[bold white]action[/bold white]",
        "component", "current", "latest"
    )];
    for item in items {
        lines.push(format!(
            "[bold cyan]{}[/bold cyan]{sep}{}{sep}{}{sep}[{c}]{}[/{c}]",
            escape(&format!("{:<w0$}", item.label())),
            escape(&format!("{:<w1$}", item.current)),
            escape(&format!("{:<w2$}", item.latest)),
            item.action.text(),
            c = item.action.color(),
        ));
    }
    lines
}

fn fail(message: &str) -> ! {
    error_line(&escape(message))
}

/// `-u [all]`: update and exit.
pub fn run(exe_dir: &Path, all: bool, no_prompt: bool) -> ! {
    let platform = Platform::current();
    let Some(names) = platform_names(platform) else {
        fail(&format!(
            "no deew build for this platform ({})",
            platform.describe()
        ));
    };
    if let Err(e) = check_writable(exe_dir) {
        fail(&e);
    }
    let mut exe =
        std::env::current_exe().unwrap_or_else(|e| fail(&format!("cannot find deew: {e}")));
    #[cfg(unix)]
    if cfg!(target_os = "macos")
        && migrate_macos_names(exe_dir)
        && exe == exe_dir.join("deew-macos")
    {
        exe = exe_dir.join("deew");
    }
    let app_dirs = AppDirs::current();
    let gui_dir = gui_dir(&names, exe_dir, &app_dirs, &|d| check_writable(d).is_ok());
    let agent = agent();
    let Release { tag, url, assets } = latest_release(&agent, REPO).unwrap_or_else(|e| fail(&e));
    let versions = fetch_versions(&agent, &assets);
    let items = make_plan(&Context {
        names,
        dir: exe_dir,
        gui_dir: &gui_dir,
        exe: &exe,
        deew_version: env!("CARGO_PKG_VERSION"),
        all,
        tag: &tag,
        assets: &assets,
        versions: &versions,
    });

    for line in table_lines(&items, color_enabled()) {
        rprintln!("{line}");
    }
    let release_url = url.unwrap_or_else(|| RELEASES_URL.to_string());
    rprintln!("[bold cyan]Release:[/bold cyan] {}", escape(&release_url));
    if !items.iter().any(|i| i.action.todo()) {
        rprintln!("[bold green]Everything is up to date.[/bold green]");
        std::process::exit(0);
    }
    let changes = changes_lines(&items);
    if !changes.is_empty() {
        rprintln!("");
        for line in changes {
            rprintln!("{line}");
        }
        rprintln!("");
    }
    let question = "Update now?";
    if no_prompt {
        crate::events::warning(question);
        rprintln!(
            "[bold yellow]{question}[/bold yellow] [not bold white]Continuing (-np).[/not bold white]"
        );
    } else if !crate::prompt::confirm(question) {
        std::process::exit(1);
    }

    // every folder that is written must be writable
    if items.iter().any(|i| i.comp == Comp::Gui && i.action.todo()) && gui_dir != exe_dir {
        if !gui_dir.exists() {
            let _ = std::fs::create_dir_all(&gui_dir);
        }
        let advice = "Run as an admin user or move deew-gui.app to ~/Applications";
        let result = if gui_dir == app_dirs.system {
            check_writable_with(&gui_dir, advice)
                .map_err(|e| e.replacen("cannot write to", "can't write to", 1))
        } else {
            check_writable(&gui_dir)
        };
        if let Err(e) = result {
            fail(&e);
        }
    }

    // download and verify everything first, nothing is replaced before that
    let todo: Vec<&Item> = items.iter().filter(|i| i.action.todo()).collect();
    let rows: Vec<Arc<Row>> = todo
        .iter()
        .map(|i| Arc::new(Row::new(i.comp.name(), names.local(i.comp).to_string())))
        .collect();
    let staged: Vec<Mutex<Option<Result<Staged, String>>>> =
        todo.iter().map(|_| Mutex::new(None)).collect();
    with_live_rows(&rows, || {
        std::thread::scope(|scope| {
            for ((item, row), slot) in todo.iter().zip(&rows).zip(&staged) {
                let (agent, names, gui_dir) = (&agent, &names, gui_dir.as_path());
                scope.spawn(move || {
                    let result = stage(agent, exe_dir, gui_dir, names, item, row);
                    row.finish(result.is_ok());
                    *slot.lock().expect("staged") = Some(result);
                });
            }
        });
    });
    let mut ready: Vec<(&Item, Staged)> = Vec::new();
    let mut failed = false;
    for (item, slot) in todo.iter().zip(staged) {
        match slot.into_inner().expect("staged") {
            Some(Ok(staged)) => ready.push((item, staged)),
            Some(Err(reason)) => {
                failed = true;
                rprintln!(
                    "[color(231) on red]ERROR:[/color(231) on red] failed to download [bold yellow]{}[/bold yellow]: {}",
                    item.comp.name(),
                    escape(&reason)
                );
            }
            None => failed = true,
        }
    }
    if failed {
        // removes the downloads, nothing was changed
        drop(ready);
        rprintln!("Nothing was updated.");
        std::process::exit(1);
    }

    // deew itself last
    ready.sort_by_key(|(item, _)| item.comp == Comp::Deew);
    let mut done: Vec<&Item> = Vec::new();
    for (item, staged) in &ready {
        match install(staged) {
            Ok(()) => {
                if let Some(old) = &item.remove_after {
                    let _ = std::fs::remove_file(old);
                }
                done.push(item);
            }
            Err(reason) => {
                rprintln!(
                    "[color(231) on red]ERROR:[/color(231) on red] failed to update [bold yellow]{}[/bold yellow]: {}",
                    item.comp.name(),
                    escape(&reason)
                );
                if !done.is_empty() {
                    rprintln!(
                        "Already updated: {}.",
                        done.iter()
                            .map(|i| i.comp.name())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                drop(ready);
                std::process::exit(1);
            }
        }
    }
    drop(ready);

    for item in &done {
        let verb = if item.action == Action::Install {
            "Installed"
        } else {
            "Updated"
        };
        let version = if item.latest == "?" {
            String::new()
        } else {
            format!(" ({})", escape(&item.latest))
        };
        rprintln!(
            "[bold green]{verb}[/bold green] [bold cyan]{}[/bold cyan]{version}",
            item.comp.name()
        );
    }
    rprintln!(
        "[bold cyan]Saved to:[/bold cyan] {}",
        escape(&exe_dir.display().to_string())
    );
    for item in done.iter().filter(|i| i.place.is_some()) {
        if let Some(place) = &item.place {
            rprintln!(
                "[bold cyan]{} saved to:[/bold cyan] {}",
                item.comp.name(),
                escape(&place.display().to_string())
            );
        }
    }
    if done
        .iter()
        .any(|i| i.comp != Comp::Deew && i.action == Action::Update)
    {
        rprintln!("Restart deew-gui/deew-web if they are running.");
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: Platform = Platform {
        os: Os::Linux,
        arch: Arch::X86_64,
    };

    fn sha(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    fn asset(name: &str, content: &[u8]) -> Asset {
        Asset {
            name: name.to_string(),
            url: format!("https://example.invalid/{name}"),
            digest: Some(format!("sha256:{}", sha(content))),
        }
    }

    #[test]
    fn version_comparison() {
        let c = |a: &str, b: &str| compare_versions(Some(a), Some(b));
        assert_eq!(c("5.5.4", "5.5.3"), Some(Ordering::Greater));
        assert_eq!(c("5.5.4", "v5.5.4"), Some(Ordering::Equal));
        assert_eq!(c("5.5", "5.5.0"), Some(Ordering::Equal));
        assert_eq!(c("5.5.4", "5.10.0"), Some(Ordering::Less));
        assert_eq!(c("5.5.4-dev", "5.5.4"), None);
        assert_eq!(c("", "5.5.4"), None);
        assert_eq!(compare_versions(None, Some("1.0.0")), None);
    }

    #[test]
    fn plan_never_downgrades() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("deew");
        std::fs::write(&exe, b"self built").unwrap();
        let assets = [asset("deew", b"release")];
        let names = platform_names(LINUX).unwrap();
        let plan = |tag: &str| {
            make_plan(&Context {
                names,
                dir: dir.path(),
                gui_dir: dir.path(),
                exe: &exe,
                deew_version: "5.5.4",
                all: false,
                tag,
                assets: &assets,
                versions: &Versions::default(),
            })
        };
        // newer than the release: left alone, nothing to download
        let items = plan("v5.5.3");
        assert_eq!(items[0].action, Action::Newer);
        assert!(items[0].asset.is_none() && !items[0].action.todo());
        // same version, different digest: up to date
        assert_eq!(plan("v5.5.4")[0].action, Action::UpToDate);
        // older: update
        let items = plan("v5.6.0");
        assert_eq!(items[0].action, Action::Update);
        assert!(items[0].asset.is_some());
        // unparsable tag: the digest decides
        assert_eq!(plan("nightly")[0].action, Action::Update);
        std::fs::write(&exe, b"release").unwrap();
        assert_eq!(plan("nightly")[0].action, Action::UpToDate);
    }

    // --- swap ---

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn windows_style_swap_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let (dest, new) = (dir.path().join("deew.exe"), dir.path().join("missing.new"));
        std::fs::write(&dest, "old").unwrap();
        // the second rename fails: the old file is back
        assert!(swap_file(&dest, &new, true).is_err());
        assert_eq!(read(&dest), "old");
        assert!(!dir.path().join("deew.exe.old").exists());
    }

    #[test]
    #[cfg(unix)]
    fn macos_names_are_migrated() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("deew-macos"), "bin").unwrap();
        assert!(migrate_macos_names(dir.path()));
        assert_eq!(read(&dir.path().join("deew")), "bin");
        let link = dir.path().join("deew-macos");
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_link(&link).unwrap(), Path::new("deew"));
        assert!(!migrate_macos_names(dir.path()));
    }
}
