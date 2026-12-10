//! `-gt`: download the latest ffmpeg, ffprobe, truehdd, harletty and dee_shim
//! next to the deew executable, the ones that are missing or out of date.

use crate::error::escape;
use crate::interrupt;
use crate::live::Live;
use crate::markup::color_enabled;
use crate::rprintln;
use crate::term::console_width;
use crate::tools::{self, Version, version_numbers};
use crate::ui::{download_tail_text, separator, tool_text, two_line_bar, two_lines};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ureq::ResponseExt;

const GITHUB_API: &str = "https://api.github.com/repos";
const FFMPEG_BUILDS_REPO: &str = "FFmpeg-Builds/FFmpeg-Builds";
const TRUEHDD_REPO: &str = "truehdd/truehdd";
// The fork carries Auro-3D from PCM, the universal macOS build and the crate
// version in `--version` (PRs to harletty/harletty-bridge); switch back once
// they are merged.
const HARLETTY_REPO: &str = "pcrlnd/harletty-bridge";
/// The fork's binary reports `0.9.0-pcr` for the release tag `v0.9.0`, so an
/// upstream `0.9.0` is not the fork's build. Remove this (set it to `""`) when
/// `HARLETTY_REPO` is upstream again.
const HARLETTY_VERSION_SUFFIX: &str = "-pcr";
/// The CLI archives of the harletty release (`harletty-cli-v0.9.0-linux-x86_64.zip`),
/// not the `harletty-bridge-*` plugins.
const HARLETTY_PREFIX: &str = "harletty-cli-";
const DEE_SHIM_REPO: &str = "truehdd/dee-shim";
const MACOS_FFMPEG: &str = "https://ffmpeg.martin-riedl.de/redirect/latest/macos";

/// Width of the bar, narrower than the encoding bar.
const BAR_CELLS: usize = 20;
/// Width of the tool name column.
const NAME_WIDTH: usize = 8;
/// Width of the status column (`downloading...`).
const STATUS_WIDTH: usize = 14;
/// Share of the bar that is the download, the rest is the unpacking.
pub(crate) const DOWNLOAD_SHARE: f64 = 0.9;
/// A transfer that gets no data for this long fails.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const CHUNK: usize = 64 * 1024;

// --- platform and asset selection ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Linux,
    Windows,
    Darwin,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub os: Os,
    pub arch: Arch,
}

impl Platform {
    pub fn current() -> Platform {
        let os = if cfg!(target_os = "linux") {
            Os::Linux
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Darwin
        } else {
            Os::Other
        };
        let arch = if cfg!(target_arch = "x86_64") {
            Arch::X86_64
        } else if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            Arch::Other
        };
        Platform { os, arch }
    }

    pub fn describe(self) -> String {
        let os = match self.os {
            Os::Linux => "Linux",
            Os::Windows => "Windows",
            Os::Darwin => "macOS",
            Os::Other => "this OS",
        };
        let arch = match self.arch {
            Arch::X86_64 => "x86_64",
            Arch::Aarch64 => "aarch64",
            Arch::Other => "this CPU",
        };
        format!("{os} {arch}")
    }
}

/// `ffmpeg-n9.0-latest-linux64-gpl-9.0.tar.xz` style platform tag.
fn btbn_tag(platform: Platform) -> Option<&'static str> {
    match (platform.os, platform.arch) {
        (Os::Linux, Arch::X86_64) => Some("linux64"),
        (Os::Windows, Arch::X86_64) => Some("win64"),
        _ => None,
    }
}

/// The version of `ffmpeg-nX.Y-latest-<tag>-gpl-X.Y.<tar.xz|zip>`, if `name`
/// is exactly such a stable build (no master, lgpl, shared or other arch).
fn btbn_version(name: &str, tag: &str) -> Option<Vec<u64>> {
    let rest = name.strip_prefix("ffmpeg-n")?;
    let (version, rest) = rest.split_once("-latest-")?;
    let rest = rest.strip_prefix(tag)?.strip_prefix("-gpl-")?;
    let ext = rest.strip_prefix(version)?.strip_prefix('.')?;
    if ext != "tar.xz" && ext != "zip" {
        return None;
    }
    let parts: Option<Vec<u64>> = version.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| p.len() >= 2)
}

/// The stable GPL static build with the highest version.
fn pick_btbn<'a>(names: &[&'a str], tag: &str) -> Option<&'a str> {
    names
        .iter()
        .filter_map(|&n| btbn_version(n, tag).map(|v| (v, n)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, n)| n)
}

/// Suffix of the truehdd asset (`truehdd-0.6.2-<suffix>`).
fn truehdd_suffix(platform: Platform) -> Option<&'static str> {
    match (platform.os, platform.arch) {
        (Os::Linux, Arch::X86_64) => Some("-x86_64-unknown-linux-gnu.tar.gz"),
        (Os::Windows, Arch::X86_64) => Some("-x86_64-pc-windows-msvc.zip"),
        (Os::Darwin, Arch::X86_64 | Arch::Aarch64) => Some("-universal-macOS.zip"),
        _ => None,
    }
}

/// Suffixes of the harletty asset (`harletty-cli-v0.9.0<suffix>`), tried in
/// order. Only x86_64 Linux and Windows and macOS are built: universal, or
/// (upstream) arm64 only. Empty: no build.
fn harletty_suffixes(platform: Platform) -> &'static [&'static str] {
    match (platform.os, platform.arch) {
        (Os::Linux, Arch::X86_64) => &["-linux-x86_64.zip"],
        (Os::Windows, Arch::X86_64) => &["-windows-x86_64.zip"],
        (Os::Darwin, Arch::Aarch64) => &["-macos-universal.zip", "-macos-arm64.zip"],
        (Os::Darwin, Arch::X86_64) => &["-macos-universal.zip"],
        _ => &[],
    }
}

/// Suffix of the dee_shim asset. Only x86_64 is built, on Apple silicon it
/// runs under Rosetta.
fn dee_shim_suffix(platform: Platform) -> Option<&'static str> {
    match (platform.os, platform.arch) {
        (Os::Linux, Arch::X86_64) => Some("-linux-x86_64.tar.gz"),
        (Os::Windows, Arch::X86_64) => Some("-windows-x86_64.zip"),
        (Os::Darwin, Arch::X86_64 | Arch::Aarch64) => Some("-macos-x86_64.tar.gz"),
        _ => None,
    }
}

/// The first asset that starts with `prefix` (empty: any) and ends with `suffix`.
fn pick_suffix<'a>(names: &[&'a str], prefix: &str, suffix: &str) -> Option<&'a str> {
    names
        .iter()
        .copied()
        .find(|n| n.starts_with(prefix) && n.ends_with(suffix))
}

/// The first asset matching one of `suffixes`, which are tried in order.
fn pick_first_suffix<'a>(names: &[&'a str], prefix: &str, suffixes: &[&str]) -> Option<&'a str> {
    suffixes
        .iter()
        .find_map(|suffix| pick_suffix(names, prefix, suffix))
}

/// The macOS ffmpeg/ffprobe redirect URL of the architecture deew runs on.
fn macos_url(platform: Platform, tool: &str) -> Option<String> {
    let arch = match platform.arch {
        Arch::Aarch64 => "arm64",
        Arch::X86_64 => "amd64",
        Arch::Other => return None,
    };
    Some(format!("{MACOS_FFMPEG}/{arch}/release/{tool}.zip"))
}

// --- checksums ---

pub(crate) fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The SHA256 out of the text of a `.sha256` file: `<hex>  name`, a bare
/// `<hex>` or a list of those (then the line of `name`).
fn parse_sha256(text: &str, name: &str) -> Option<String> {
    for line in text.lines() {
        let mut tokens = line.split_whitespace();
        let Some(hash) = tokens.next().filter(|h| is_sha256(h)) else {
            continue;
        };
        match tokens.next() {
            None => return Some(hash.to_ascii_lowercase()),
            Some(file) => {
                let file = file.trim_start_matches('*').trim_start_matches("./");
                if file == name {
                    return Some(hash.to_ascii_lowercase());
                }
            }
        }
    }
    None
}

/// The last path segment of a URL, without any `?query` or `#fragment`.
fn url_file_name(url: &str) -> &str {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

// --- tools, rows and progress ---

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Downloading,
    Unpacking,
    Done,
    Failed,
    /// No build of the tool for this platform: nothing is downloaded and
    /// that is not a failure.
    Skipped,
}

impl Status {
    fn text(self) -> &'static str {
        match self {
            Status::Downloading => "downloading...",
            Status::Unpacking => "unpacking...",
            Status::Done => "done",
            Status::Failed => "failed",
            Status::Skipped => "not available",
        }
    }
}

/// Position of a bar (0 to 1) while `done` of `total` bytes are processed:
/// the download is the first 90 %, the unpacking the rest. `None` while the
/// total is unknown.
pub fn overall_fraction(status: Status, done: u64, total: Option<u64>) -> Option<f64> {
    let part = |total: u64| {
        if total == 0 {
            1.0
        } else {
            (done as f64 / total as f64).clamp(0.0, 1.0)
        }
    };
    match status {
        Status::Downloading => total.map(|t| part(t) * DOWNLOAD_SHARE),
        Status::Unpacking => total.map(|t| DOWNLOAD_SHARE + part(t) * (1.0 - DOWNLOAD_SHARE)),
        Status::Done => Some(1.0),
        Status::Failed => total.map(|t| part(t) * DOWNLOAD_SHARE),
        Status::Skipped => None,
    }
}

/// The lines of a row for a console `width` wide, like the encoding bars:
/// `truehdd  │ unpacking...   │ bar 95.00% - ~0:03 left`, or below 80
/// columns `truehdd  │ unpacking...` with the bar on a line of its own.
/// `secs` moves a pulsing bar and is the base of the remaining time.
pub(crate) fn row_lines(
    name: &str,
    status: Status,
    fraction: Option<f64>,
    secs: f64,
    width: usize,
    color: bool,
) -> Vec<String> {
    let pad = " ".repeat(NAME_WIDTH.saturating_sub(name.len()));
    let name = format!("{}{pad}", tool_text(name, color));
    let separator = separator(color);
    // nothing to download: no bar, no percent
    if status == Status::Skipped {
        return vec![format!("{name}{separator}{}", status.text())];
    }
    // a failed bar stands still: no remaining time
    let secs = if status == Status::Failed { 0.0 } else { secs };
    if two_lines(width) {
        let cells = two_line_bar(width).min(BAR_CELLS);
        vec![
            format!("{name}{separator}{}", status.text()),
            download_tail_text(fraction, secs, cells, color),
        ]
    } else {
        vec![format!(
            "{name}{separator}{:<STATUS_WIDTH$}{separator}{}",
            status.text(),
            download_tail_text(fraction, secs, BAR_CELLS, color),
        )]
    }
}

/// One tool and its progress line.
pub(crate) struct Row {
    pub(crate) name: &'static str,
    pub(crate) file: String,
    /// When the row was created; drives the pulsing bar.
    started: Instant,
    /// When the size became known; the base of the remaining time.
    sized: Mutex<Option<Instant>>,
    pub(crate) state: Mutex<(Status, Option<f64>)>,
}

impl Row {
    pub(crate) fn new(name: &'static str, file: String) -> Row {
        Row {
            name,
            file,
            started: Instant::now(),
            sized: Mutex::new(None),
            state: Mutex::new((Status::Downloading, None)),
        }
    }

    pub(crate) fn set(&self, status: Status, fraction: Option<f64>) {
        // only a finished tool shows 100 %
        let fraction = fraction.map(|f| {
            if status == Status::Done {
                f
            } else {
                f.min(0.9999)
            }
        });
        if fraction.is_some() {
            self.sized
                .lock()
                .expect("row sized")
                .get_or_insert_with(Instant::now);
        }
        *self.state.lock().expect("row state") = (status, fraction);
    }

    /// The lines of the row on a terminal `width` columns wide.
    pub(crate) fn lines(&self, width: usize, color: bool) -> Vec<String> {
        let (status, fraction) = *self.state.lock().expect("row state");
        let since = self
            .sized
            .lock()
            .expect("row sized")
            .unwrap_or(self.started);
        let secs = since.elapsed().as_secs_f64();
        row_lines(self.name, status, fraction, secs, width, color)
    }

    pub(crate) fn progress(&self, status: Status, done: u64, total: Option<u64>) {
        self.set(status, overall_fraction(status, done, total));
    }

    pub(crate) fn finish(&self, ok: bool) {
        if ok {
            self.set(Status::Done, Some(1.0));
        } else {
            let fraction = self.state.lock().expect("row state").1;
            self.set(Status::Failed, fraction.or(Some(0.0)));
        }
    }
}

// --- files ---

/// A file that is removed when dropped, unless it was renamed into place.
pub(crate) struct TempFile {
    pub(crate) path: PathBuf,
}

impl TempFile {
    pub(crate) fn at(path: PathBuf) -> TempFile {
        TempFile { path }
    }

    pub(crate) fn new(dir: &Path, tag: &str, ext: &str) -> TempFile {
        TempFile {
            path: dir.join(format!(".deew-gt-{}-{tag}.{ext}", std::process::id())),
        }
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub(crate) fn check_interrupt() -> Result<(), String> {
    if interrupt::is_interrupted() {
        Err("interrupted".to_string())
    } else {
        Ok(())
    }
}

#[cfg(unix)]
pub(crate) fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
pub(crate) fn make_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}

// --- download ---

pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .accept_encoding("identity")
        .build()
        .into()
}

fn get(agent: &ureq::Agent, url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    agent
        .get(url)
        .header("User-Agent", format!("deew/{}", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json, */*")
        .call()
        .map_err(|e| e.to_string())
}

pub(crate) fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    get(agent, url)?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

#[derive(Debug, Clone)]
pub(crate) struct Asset {
    pub(crate) name: String,
    pub(crate) url: String,
    pub(crate) digest: Option<String>,
}

/// The latest release of a GitHub repo.
pub(crate) struct Release {
    pub(crate) tag: String,
    pub(crate) url: Option<String>,
    pub(crate) assets: Vec<Asset>,
}

fn release_assets(agent: &ureq::Agent, repo: &str) -> Result<Vec<Asset>, String> {
    tagged_release(agent, repo, "latest").map(|r| r.assets)
}

pub(crate) fn latest_release(agent: &ureq::Agent, repo: &str) -> Result<Release, String> {
    release(
        agent,
        repo,
        "latest",
        &format!("the latest release of {repo}"),
    )
}

/// The release with the given tag (not GitHub's "latest" release).
fn tagged_release(agent: &ureq::Agent, repo: &str, tag: &str) -> Result<Release, String> {
    release(
        agent,
        repo,
        &format!("tags/{tag}"),
        &format!("the `{tag}` release of {repo}"),
    )
}

fn release(agent: &ureq::Agent, repo: &str, path: &str, what: &str) -> Result<Release, String> {
    let text = get_text(agent, &format!("{GITHUB_API}/{repo}/releases/{path}"))
        .map_err(|e| format!("cannot read {what}: {e}"))?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let assets = json
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or_else(|| format!("{what} has no assets"))?;
    let field =
        |a: &serde_json::Value, key: &str| a.get(key).and_then(|v| v.as_str()).map(str::to_string);
    let assets = assets
        .iter()
        .filter_map(|a| {
            Some(Asset {
                name: field(a, "name")?,
                url: field(a, "browser_download_url")?,
                digest: field(a, "digest"),
            })
        })
        .collect();
    Ok(Release {
        tag: field(&json, "tag_name").unwrap_or_default(),
        url: field(&json, "html_url"),
        assets,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Archive {
    TarGz,
    TarXz,
    Zip,
}

impl Archive {
    fn of(name: &str) -> Option<Archive> {
        if name.ends_with(".tar.gz") {
            Some(Archive::TarGz)
        } else if name.ends_with(".tar.xz") {
            Some(Archive::TarXz)
        } else if name.ends_with(".zip") {
            Some(Archive::Zip)
        } else {
            None
        }
    }
}

/// Where the expected SHA256 of an archive comes from.
pub(crate) enum Checksum {
    None,
    Known(String),
    /// A text file with the hash.
    Url {
        url: String,
        name: String,
    },
    /// `<final URL after the redirects>.sha256`
    NextToFinalUrl,
}

pub(crate) struct Plan {
    pub(crate) url: String,
    pub(crate) archive: Archive,
    pub(crate) checksum: Checksum,
}

/// The plan for an asset of a GitHub release: a `.sha256` file next to it,
/// else the checksums file of the release, else the digest GitHub computed.
fn plan_for_asset(assets: &[Asset], asset: &Asset, list: Option<&str>) -> Result<Plan, String> {
    let archive =
        Archive::of(&asset.name).ok_or_else(|| format!("unknown archive type: {}", asset.name))?;
    let find = |name: &str| assets.iter().find(|a| a.name == name);
    let checksum = if let Some(side) = find(&format!("{}.sha256", asset.name)) {
        Checksum::Url {
            url: side.url.clone(),
            name: asset.name.clone(),
        }
    } else if let Some(list) = list.and_then(find) {
        Checksum::Url {
            url: list.url.clone(),
            name: asset.name.clone(),
        }
    } else if let Some(hash) = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|h| is_sha256(h))
    {
        Checksum::Known(hash.to_ascii_lowercase())
    } else {
        Checksum::None
    };
    Ok(Plan {
        url: asset.url.clone(),
        archive,
        checksum,
    })
}

/// A download that was started: its body and the final URL.
struct Transfer {
    body: ureq::Body,
    total: Option<u64>,
    final_url: String,
}

fn start(agent: &ureq::Agent, url: &str) -> Result<Transfer, String> {
    let response = get(agent, url)?;
    let final_url = response.get_uri().to_string();
    let total = response.body().content_length();
    Ok(Transfer {
        body: response.into_parts().1,
        total,
        final_url,
    })
}

/// Read the body in a thread so a stalled connection can be given up on.
fn spawn_reader(body: ureq::Body) -> mpsc::Receiver<io::Result<Vec<u8>>> {
    let (tx, rx) = mpsc::sync_channel(8);
    std::thread::spawn(move || {
        let mut reader = body.into_reader();
        loop {
            let mut buf = vec![0u8; CHUNK];
            match reader.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => {
                    buf.truncate(n);
                    if tx.send(Ok(buf)).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            }
        }
    });
    rx
}

/// Download the plan's archive into `dest`, verify its SHA256.
pub(crate) fn fetch_archive(
    agent: &ureq::Agent,
    plan: &Plan,
    dest: &Path,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<(), String> {
    let transfer = start(agent, &plan.url)?;
    let expected = match &plan.checksum {
        Checksum::None => None,
        Checksum::Known(hash) => Some(hash.clone()),
        Checksum::Url { url, name } => {
            let text =
                get_text(agent, url).map_err(|e| format!("cannot read the checksum: {e}"))?;
            Some(
                parse_sha256(&text, name)
                    .ok_or("no SHA256 for the archive in the checksum file")?,
            )
        }
        Checksum::NextToFinalUrl => {
            let url = format!("{}.sha256", transfer.final_url);
            let text =
                get_text(agent, &url).map_err(|e| format!("cannot read the checksum: {e}"))?;
            let name = url_file_name(&transfer.final_url);
            Some(parse_sha256(&text, name).ok_or("the checksum file has no SHA256")?)
        }
    };
    let total = transfer.total;
    progress(0, total);
    let rx = spawn_reader(transfer.body);
    let mut out = BufWriter::with_capacity(1 << 20, File::create(dest).map_err(|e| e.to_string())?);
    let mut hasher = Sha256::new();
    let mut received = 0u64;
    let mut idle = std::time::Instant::now();
    loop {
        check_interrupt()?;
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(chunk)) => {
                hasher.update(&chunk);
                out.write_all(&chunk)
                    .map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
                received += chunk.len() as u64;
                progress(received, total);
                idle = std::time::Instant::now();
            }
            Ok(Err(e)) => return Err(format!("download failed: {e}")),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                if idle.elapsed() >= IDLE_TIMEOUT {
                    return Err("download stalled (no data for 30 seconds)".to_string());
                }
            }
        }
    }
    out.flush()
        .map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
    if let Some(total) = total
        && received != total
    {
        return Err(format!("download incomplete ({received} of {total} bytes)"));
    }
    if let Some(expected) = expected {
        let actual = hex(&hasher.finalize());
        if actual != expected {
            return Err("SHA256 mismatch, the download is corrupt".to_string());
        }
    }
    Ok(())
}

// --- unpacking ---

/// A file to take out of an archive.
struct Target<'a> {
    row: &'a Row,
    dir: &'a Path,
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Copy `size` bytes of `reader` to the temp name next to the destination,
/// then rename it into place.
fn write_entry(reader: &mut dyn Read, size: u64, target: &Target) -> Result<(), String> {
    let dest = target.dir.join(&target.row.file);
    let part = TempFile::new(target.dir, &target.row.file, "part");
    let fail = |e: io::Error| format!("cannot write {}: {e}", part.path.display());
    let mut out = BufWriter::with_capacity(1 << 20, File::create(&part.path).map_err(fail)?);
    let mut buf = vec![0u8; CHUNK];
    let mut written = 0u64;
    target.row.progress(Status::Unpacking, 0, Some(size));
    loop {
        check_interrupt()?;
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("cannot unpack {}: {e}", target.row.file))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(fail)?;
        written += n as u64;
        target.row.progress(Status::Unpacking, written, Some(size));
    }
    out.flush().map_err(fail)?;
    drop(out);
    make_executable(&part.path).map_err(fail)?;
    std::fs::rename(&part.path, &dest)
        .map_err(|e| format!("cannot replace {}: {e}", dest.display()))?;
    // renamed: nothing left to remove
    std::mem::forget(part);
    Ok(())
}

fn not_found(target: &Target) -> String {
    format!("{} not found in the archive", target.row.file)
}

fn unpack_tar(reader: impl Read, targets: &[Target]) -> Vec<Result<(), String>> {
    let mut results: Vec<Option<Result<(), String>>> = targets.iter().map(|_| None).collect();
    let mut archive = tar::Archive::new(reader);
    let entries = match archive.entries() {
        Ok(entries) => entries,
        Err(e) => return fail_all(targets, &format!("cannot read the archive: {e}")),
    };
    for entry in entries {
        if results.iter().all(Option::is_some) {
            break;
        }
        let mut entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                let message = format!("cannot read the archive: {e}");
                for r in results.iter_mut().filter(|r| r.is_none()) {
                    *r = Some(Err(message.clone()));
                }
                break;
            }
        };
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let Ok(path) = entry.path() else { continue };
        let name = base_name(&path.to_string_lossy()).to_string();
        let size = entry.size();
        if let Some(i) = targets
            .iter()
            .enumerate()
            .position(|(i, t)| results[i].is_none() && t.row.file == name)
        {
            results[i] = Some(write_entry(&mut entry, size, &targets[i]));
        }
    }
    results
        .into_iter()
        .zip(targets)
        .map(|(r, t)| r.unwrap_or_else(|| Err(not_found(t))))
        .collect()
}

fn unpack_zip(path: &Path, targets: &[Target]) -> Vec<Result<(), String>> {
    let open = || -> Result<zip::ZipArchive<BufReader<File>>, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        zip::ZipArchive::new(BufReader::new(file)).map_err(|e| e.to_string())
    };
    let mut archive = match open() {
        Ok(a) => a,
        Err(e) => return fail_all(targets, &format!("cannot read the archive: {e}")),
    };
    let mut names: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index_raw(i)
            && entry.is_file()
            && let Ok(name) = entry.name()
        {
            names.push((i, base_name(&name).to_string()));
        }
    }
    targets
        .iter()
        .map(|t| {
            let (index, _) = names
                .iter()
                .find(|(_, n)| *n == t.row.file)
                .ok_or_else(|| not_found(t))?;
            let mut entry = archive.by_index(*index).map_err(|e| e.to_string())?;
            let size = entry.size();
            write_entry(&mut entry, size, t)
        })
        .collect()
}

fn fail_all(targets: &[Target], message: &str) -> Vec<Result<(), String>> {
    targets.iter().map(|_| Err(message.to_string())).collect()
}

fn unpack(archive: Archive, path: &Path, targets: &[Target]) -> Vec<Result<(), String>> {
    let open = || File::open(path).map_err(|e| e.to_string());
    match archive {
        Archive::Zip => unpack_zip(path, targets),
        Archive::TarGz => match open() {
            Ok(file) => unpack_tar(flate2::read::GzDecoder::new(BufReader::new(file)), targets),
            Err(e) => fail_all(targets, &e),
        },
        Archive::TarXz => {
            let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(8)) as u32;
            let reader = open().and_then(|file| {
                lzma_rust2::XzReaderMt::new(file, false, workers).map_err(|e| e.to_string())
            });
            match reader {
                Ok(reader) => unpack_tar(reader, targets),
                Err(e) => fail_all(targets, &format!("cannot read the archive: {e}")),
            }
        }
    }
}

// --- what needs updating ---

/// The installed tool next to deew.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Current {
    Missing,
    /// Not in the deew folder, but in the `PATH` (its version, if it can be
    /// read): `-gt` only manages the deew folder, so it is still installed.
    Elsewhere(Option<String>),
    /// There, but its version can't be read.
    Unknown,
    Found(String),
}

impl Current {
    fn text(&self) -> String {
        match self {
            Current::Missing => "not installed".to_string(),
            Current::Elsewhere(Some(v)) => format!("not installed (PATH: {v})"),
            Current::Elsewhere(None) => "not installed (in PATH)".to_string(),
            Current::Unknown => "unknown".to_string(),
            Current::Found(v) => v.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Install,
    Update,
    /// Installed, but the latest version is not known: fetched anyway.
    Download,
    UpToDate,
    /// The installed version is newer than the release: never downgraded.
    Newer,
    /// No build for the platform.
    Unavailable,
    Failed,
}

impl Action {
    fn text(self) -> &'static str {
        match self {
            Action::Install => "install",
            Action::Update => "update",
            Action::Download => "download",
            Action::UpToDate => "up to date",
            Action::Newer => "newer than the release",
            Action::Unavailable => "not available",
            Action::Failed => "failed",
        }
    }

    fn color(self) -> &'static str {
        match self {
            Action::Install | Action::Update | Action::Download => "bold yellow",
            Action::UpToDate => "green",
            Action::Newer | Action::Unavailable => "not bold white",
            Action::Failed => "red",
        }
    }

    fn todo(self) -> bool {
        matches!(self, Action::Install | Action::Update | Action::Download)
    }
}

/// `0.5.0` of `0.5.0+g6a82dad`, `v0.5.0` or `n9.0-3-gabc`.
fn version_numbers_of(version: &str) -> Option<[u64; 3]> {
    version_numbers(version.trim().trim_start_matches(['v', 'n']))
}

/// What to do about a tool. `exact`: only `latest` itself (build metadata
/// aside) is up to date, not the same numbers with another suffix. `depth`:
/// how many of the numbers are compared (ffmpeg's `n9.0` builds are 9.0.x).
fn decide(current: &Current, latest: Option<&str>, exact: bool, depth: usize) -> Action {
    let have = match current {
        Current::Missing | Current::Elsewhere(_) => return Action::Install,
        Current::Unknown => None,
        Current::Found(v) => Some(v.as_str()),
    };
    let Some(want) = latest else {
        return Action::Download;
    };
    let Some(have) = have else {
        return Action::Update;
    };
    let (Some(have_n), Some(want_n)) = (version_numbers_of(have), version_numbers_of(want)) else {
        return Action::Update;
    };
    if exact && have.trim_start_matches('v').split('+').next() == Some(want) {
        return Action::UpToDate;
    }
    match have_n[..depth].cmp(&want_n[..depth]) {
        Ordering::Greater => Action::Newer,
        Ordering::Equal if !exact => Action::UpToDate,
        _ => Action::Update,
    }
}

/// The version of the program `name` at `program`.
fn probe(name: &str, program: String) -> Version {
    match name {
        "truehdd" => tools::truehdd_version(&program),
        "harletty" => tools::harletty_version(&program),
        "dee_shim" => tools::shim_version(&tools::Shim { run: program }),
        _ => tools::version_of(&program, &["-version"]),
    }
}

/// The tool `name` in `dir` (only there counts as installed; one in the
/// `PATH` is noted).
fn installed(dir: &Path, name: &str) -> Current {
    let path = dir.join(exe(name));
    if !path.is_file() {
        let cwd = std::env::current_dir().unwrap_or_default();
        return match tools::find_program(name, dir, &cwd) {
            Some(other) => Current::Elsewhere(match probe(name, other) {
                Version::Found(v) => Some(v),
                _ => None,
            }),
            None => Current::Missing,
        };
    }
    match probe(name, path.to_string_lossy().into_owned()) {
        Version::Found(v) => Current::Found(v),
        _ => Current::Unknown,
    }
}

/// A row of the table: tool, installed version, latest version, action.
struct Line {
    name: &'static str,
    current: String,
    latest: String,
    action: Action,
}

fn table_lines(items: &[Line], color: bool) -> Vec<String> {
    let width = |f: &dyn Fn(&Line) -> usize, header: &str| {
        items.iter().map(f).chain([header.len()]).max().unwrap_or(0)
    };
    let (w0, w1, w2) = (
        width(&|i| i.name.len(), "tool"),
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
        "tool", "current", "latest"
    )];
    for item in items {
        lines.push(format!(
            "[bold cyan]{:<w0$}[/bold cyan]{sep}{}{sep}{}{sep}[{c}]{}[/{c}]",
            item.name,
            escape(&format!("{:<w1$}", item.current)),
            escape(&format!("{:<w2$}", item.latest)),
            item.action.text(),
            c = item.action.color(),
        ));
    }
    lines
}

// --- jobs ---

/// How a job finds its archive.
enum Source {
    /// Latest release of a GitHub repo: the asset is picked by suffix.
    Suffix {
        repo: &'static str,
        /// What the name of the asset starts with (empty for any).
        prefix: &'static str,
        /// Asset suffixes, tried in order (empty: no build for the platform).
        suffixes: Vec<&'static str>,
        /// What the installed program adds to the release's version; not
        /// empty means only that exact version counts as up to date.
        version_suffix: &'static str,
    },
    /// The ffmpeg builds of FFmpeg-Builds.
    Btbn { tag: Option<&'static str> },
    /// A fixed URL (the final URL has the checksum next to it).
    Url(Option<String>),
}

impl Source {
    /// How many numbers of the versions are compared: ffmpeg's FFmpeg-Builds builds
    /// are named by the branch (`n9.0`) but are 9.0.x.
    fn depth(&self) -> usize {
        if matches!(self, Source::Btbn { .. }) {
            2
        } else {
            3
        }
    }

    /// Whether an installed version string comes from the build scheme of
    /// this source, so that it can be compared with the latest version. A
    /// hand-copied, distro or git build is not: it is replaced.
    fn same_scheme(&self, installed: &str) -> bool {
        let installed = installed.trim();
        match self {
            Source::Suffix { .. } => true,
            // `n9.0.2-982-g836df4e858-2026...`
            Source::Btbn { .. } => installed.strip_prefix('n').is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_ascii_digit())
                    && version_numbers_of(installed).is_some()
                    && rest.contains('-')
            }),
            // `9.0.2-https://www.martin-riedl.de`
            Source::Url(_) => {
                installed.starts_with(|c: char| c.is_ascii_digit())
                    && version_numbers_of(installed).is_some()
                    && installed.contains("-https://www.martin")
            }
        }
    }

    /// Only the exact release version counts as up to date.
    fn exact(&self) -> bool {
        matches!(self, Source::Suffix { version_suffix, .. } if !version_suffix.is_empty())
    }

    /// There is no build for the platform: the tool is skipped, not failed.
    fn unavailable(&self) -> bool {
        match self {
            Source::Suffix { suffixes, .. } => suffixes.is_empty(),
            Source::Btbn { tag } => tag.is_none(),
            Source::Url(url) => url.is_none(),
        }
    }
}

/// A download plan and the version it gets (`None`: not known beforehand).
struct Resolved {
    plan: Plan,
    latest: Option<String>,
}

/// `v0.6.3` as `0.6.3`, `None` if it is not a version number.
fn clean_version(tag: &str) -> Option<String> {
    let version = tag.trim().trim_start_matches('v');
    version_numbers_of(version).map(|_| version.to_string())
}

/// The version in the final URL of a martin-riedl download
/// (`.../macos/arm64/1789931890_9.0.2/ffmpeg.zip`).
fn macos_url_version(final_url: &str) -> Option<String> {
    let path = final_url.split(['?', '#']).next()?;
    let folder = path.rsplit('/').nth(1)?;
    clean_version(folder.split_once('_')?.1)
}

/// The version from the `Location` of a 3xx answer (relative or absolute).
fn redirect_version(status: u16, location: Option<&str>) -> Option<String> {
    if !(300..400).contains(&status) {
        return None;
    }
    macos_url_version(location?)
}

fn resolve(agent: &ureq::Agent, source: &Source, platform: Platform) -> Result<Resolved, String> {
    let unsupported = || format!("not available for {}", platform.describe());
    match source {
        Source::Suffix {
            repo,
            prefix,
            suffixes,
            version_suffix,
        } => {
            if suffixes.is_empty() {
                return Err(unsupported());
            }
            let release = latest_release(agent, repo)?;
            let assets = release.assets;
            let names: Vec<&str> = assets.iter().map(|a| a.name.as_str()).collect();
            let name = pick_first_suffix(&names, prefix, suffixes).ok_or_else(|| {
                format!(
                    "no {} asset in the latest release of {repo}",
                    suffixes.join(" or ")
                )
            })?;
            let asset = assets
                .iter()
                .find(|a| a.name == name)
                .expect("picked asset");
            Ok(Resolved {
                plan: plan_for_asset(&assets, asset, None)?,
                latest: clean_version(&release.tag).map(|v| format!("{v}{version_suffix}")),
            })
        }
        Source::Btbn { tag } => {
            let tag = tag.ok_or_else(unsupported)?;
            let assets = release_assets(agent, FFMPEG_BUILDS_REPO)?;
            let names: Vec<&str> = assets.iter().map(|a| a.name.as_str()).collect();
            let name = pick_btbn(&names, tag).ok_or_else(|| {
                format!("no stable {tag} GPL build in the `latest` release of {FFMPEG_BUILDS_REPO}")
            })?;
            let asset = assets
                .iter()
                .find(|a| a.name == name)
                .expect("picked asset");
            Ok(Resolved {
                plan: plan_for_asset(&assets, asset, Some("checksums.sha256"))?,
                latest: btbn_version(name, tag)
                    .map(|v| v.iter().map(u64::to_string).collect::<Vec<_>>().join(".")),
            })
        }
        Source::Url(url) => {
            let url = url.clone().ok_or_else(unsupported)?;
            // The redirect to the current build carries its version. Ask with
            // GET and do not follow it: the server answers HEAD on /redirect/
            // with 404 (only an occasional cached 307).
            let latest = agent
                .get(&url)
                .config()
                .max_redirects(0)
                .http_status_as_error(false)
                .build()
                .header("User-Agent", format!("deew/{}", env!("CARGO_PKG_VERSION")))
                .call()
                .ok()
                .and_then(|r| {
                    let location = r.headers().get("location").and_then(|v| v.to_str().ok());
                    redirect_version(r.status().as_u16(), location)
                });
            Ok(Resolved {
                plan: Plan {
                    url,
                    archive: Archive::Zip,
                    checksum: Checksum::NextToFinalUrl,
                },
                latest,
            })
        }
    }
}

/// Download one archive and take the files of `rows` out of it.
fn run_job(exe_dir: &Path, plan: &Plan, rows: &[&Row]) -> Vec<Result<(), String>> {
    let message = |rows: &[&Row], e: String| -> Vec<Result<(), String>> {
        rows.iter().map(|_| Err(e.clone())).collect()
    };
    let agent = agent();
    let archive_tmp = TempFile::new(exe_dir, rows[0].name, "download");
    // fail early if the folder is not writable
    if let Err(e) = File::create(&archive_tmp.path) {
        return message(rows, format!("cannot write to {}: {e}", exe_dir.display()));
    }
    let progress = |done: u64, total: Option<u64>| {
        for row in rows {
            row.progress(Status::Downloading, done, total);
        }
    };
    if let Err(e) = fetch_archive(&agent, plan, &archive_tmp.path, &progress) {
        return message(rows, e);
    }
    for row in rows {
        row.set(Status::Unpacking, Some(DOWNLOAD_SHARE));
    }
    let targets: Vec<Target> = rows
        .iter()
        .map(|&row| Target { row, dir: exe_dir })
        .collect();
    unpack(plan.archive, &archive_tmp.path, &targets)
}

struct Job {
    source: Source,
    /// Indexes of the rows the job fills.
    rows: Vec<usize>,
}

fn jobs(platform: Platform) -> Vec<Job> {
    let ffmpeg_jobs = if btbn_tag(platform).is_some() || platform.os != Os::Darwin {
        vec![Job {
            source: Source::Btbn {
                tag: btbn_tag(platform),
            },
            rows: vec![3, 4],
        }]
    } else {
        vec![
            Job {
                source: Source::Url(macos_url(platform, "ffmpeg")),
                rows: vec![3],
            },
            Job {
                source: Source::Url(macos_url(platform, "ffprobe")),
                rows: vec![4],
            },
        ]
    };
    let mut all = vec![
        Job {
            source: Source::Suffix {
                repo: TRUEHDD_REPO,
                prefix: "",
                suffixes: truehdd_suffix(platform).into_iter().collect(),
                version_suffix: "",
            },
            rows: vec![0],
        },
        Job {
            source: Source::Suffix {
                repo: HARLETTY_REPO,
                prefix: HARLETTY_PREFIX,
                suffixes: harletty_suffixes(platform).to_vec(),
                version_suffix: HARLETTY_VERSION_SUFFIX,
            },
            rows: vec![1],
        },
        Job {
            source: Source::Suffix {
                repo: DEE_SHIM_REPO,
                prefix: "",
                suffixes: dee_shim_suffix(platform).into_iter().collect(),
                version_suffix: "",
            },
            rows: vec![2],
        },
    ];
    all.extend(ffmpeg_jobs);
    all
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Show the progress `rows` while `work` runs, then finish the display. Exits
/// with the interrupt status when the user stopped the work.
pub(crate) fn with_live_rows(rows: &[Arc<Row>], work: impl FnOnce()) {
    let live = {
        let rows = rows.to_vec();
        let color = color_enabled();
        Live::new(move |width| {
            rows.iter()
                .flat_map(|row| row.lines(width, color))
                .collect()
        })
    };
    let print = live.printer();
    interrupt::jobs_started(move |markup| {
        print(&crate::markup::render(markup, color_enabled()));
    });

    work();
    interrupt::jobs_ended();

    // Finish the display before anything else is printed. `process::exit`
    // runs no destructors, so the ticker has to be stopped here.
    let hidden = live.is_hidden();
    let finals: Vec<_> = rows
        .iter()
        .map(|r| (r.name, *r.state.lock().expect("row state")))
        .collect();
    live.finish(true);
    let _ = std::io::stdout().flush();

    if interrupt::is_interrupted() {
        std::process::exit(interrupt::EXIT_CODE);
    }

    // Without a terminal nothing was drawn: print the final lines.
    if hidden {
        let width = console_width();
        for (name, (status, fraction)) in finals {
            for line in row_lines(name, status, fraction, 0.0, width, false) {
                println!("{line}");
            }
        }
    }
}

/// What became of one tool of `-gt`.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Saved,
    /// No build for the platform, not a failure.
    Skipped,
    Failed(Option<String>),
}

fn verdict(status: Status, outcome: Option<Result<(), String>>) -> Verdict {
    if status == Status::Skipped {
        return Verdict::Skipped;
    }
    match outcome {
        Some(Ok(())) => Verdict::Saved,
        Some(Err(reason)) => Verdict::Failed(Some(reason)),
        None => Verdict::Failed(None),
    }
}

/// `-gt`: download the missing and outdated tools into `exe_dir` and exit.
pub fn run(exe_dir: &Path) -> ! {
    let platform = Platform::current();
    let names: [&'static str; 5] = ["truehdd", "harletty", "dee_shim", "ffmpeg", "ffprobe"];
    let jobs = jobs(platform);

    // what is installed and what is the latest, all at the same time
    let (currents, resolved) = std::thread::scope(|scope| {
        let probes: Vec<_> = names
            .iter()
            .map(|&name| scope.spawn(move || installed(exe_dir, name)))
            .collect();
        let lookups: Vec<_> = jobs
            .iter()
            .map(|job| {
                scope.spawn(move || {
                    (!job.source.unavailable()).then(|| resolve(&agent(), &job.source, platform))
                })
            })
            .collect();
        let currents: Vec<Current> = probes
            .into_iter()
            .map(|h| h.join().expect("version probe"))
            .collect();
        let resolved: Vec<Option<Result<Resolved, String>>> = lookups
            .into_iter()
            .map(|h| h.join().expect("release lookup"))
            .collect();
        (currents, resolved)
    });

    // the action of every tool; a job that downloads one archive for several
    // tools gets them all when one needs it
    let mut lines: Vec<Line> = names
        .iter()
        .zip(&currents)
        .map(|(&name, current)| Line {
            name,
            current: current.text(),
            latest: "-".to_string(),
            action: Action::Unavailable,
        })
        .collect();
    let mut failures: Vec<(&'static str, String)> = Vec::new();
    for (job, result) in jobs.iter().zip(&resolved) {
        match result {
            None => {}
            Some(Err(reason)) => {
                for &i in &job.rows {
                    lines[i].action = Action::Failed;
                    failures.push((names[i], reason.clone()));
                }
            }
            Some(Ok(found)) => {
                for &i in &job.rows {
                    lines[i].latest = found.latest.clone().unwrap_or_else(|| "unknown".into());
                    let current = match &currents[i] {
                        Current::Found(v) if !job.source.same_scheme(v) => &Current::Unknown,
                        other => other,
                    };
                    lines[i].action = decide(
                        current,
                        found.latest.as_deref(),
                        job.source.exact(),
                        job.source.depth(),
                    );
                }
                if job.rows.iter().any(|&i| lines[i].action.todo()) {
                    for &i in &job.rows {
                        if !lines[i].action.todo() {
                            lines[i].action = Action::Update;
                        }
                    }
                }
            }
        }
    }
    for line in table_lines(&lines, color_enabled()) {
        rprintln!("{line}");
    }

    let rows: Vec<Arc<Row>> = names
        .iter()
        .map(|&name| Arc::new(Row::new(name, exe(name))))
        .collect();
    let outcomes: Vec<Mutex<Option<Result<(), String>>>> =
        rows.iter().map(|_| Mutex::new(None)).collect();
    let shown: Vec<Arc<Row>> = rows
        .iter()
        .zip(&lines)
        .filter(|(_, line)| line.action.todo())
        .map(|(row, _)| row.clone())
        .collect();
    let any_todo = !shown.is_empty();
    if any_todo {
        with_live_rows(&shown, || {
            std::thread::scope(|scope| {
                for (job, result) in jobs.iter().zip(&resolved) {
                    let Some(Ok(found)) = result else { continue };
                    if !job.rows.iter().any(|&i| lines[i].action.todo()) {
                        continue;
                    }
                    let (rows, outcomes) = (&rows, &outcomes);
                    scope.spawn(move || {
                        let job_rows: Vec<&Row> =
                            job.rows.iter().map(|&i| rows[i].as_ref()).collect();
                        let results = run_job(exe_dir, &found.plan, &job_rows);
                        for ((&i, row), result) in job.rows.iter().zip(&job_rows).zip(results) {
                            row.finish(result.is_ok());
                            *outcomes[i].lock().expect("outcome") = Some(result);
                        }
                    });
                }
            });
        });
    }

    let mut failed = !failures.is_empty();
    let mut saved = Vec::new();
    for (i, &name) in names.iter().enumerate() {
        match lines[i].action {
            Action::Unavailable => rprintln!(
                "[bold cyan]Note:[/bold cyan] [bold yellow]{name}[/bold yellow]: no build for {}",
                platform.describe()
            ),
            Action::Failed => {
                if let Some((_, reason)) = failures.iter().find(|(n, _)| *n == name) {
                    rprintln!(
                        "[color(231) on red]ERROR:[/color(231) on red] failed to get [bold yellow]{}[/bold yellow]: {}",
                        name,
                        escape(reason)
                    );
                }
            }
            Action::UpToDate | Action::Newer => {}
            _ => {
                let status = rows[i].state.lock().expect("row state").0;
                match verdict(status, outcomes[i].lock().expect("outcome").take()) {
                    Verdict::Saved => saved.push(name),
                    Verdict::Skipped => {}
                    Verdict::Failed(Some(reason)) => {
                        failed = true;
                        rprintln!(
                            "[color(231) on red]ERROR:[/color(231) on red] failed to get [bold yellow]{}[/bold yellow]: {}",
                            name,
                            escape(&reason)
                        );
                    }
                    Verdict::Failed(None) => failed = true,
                }
            }
        }
    }
    if !saved.is_empty() {
        rprintln!(
            "[bold cyan]Tools saved to:[/bold cyan] {}",
            escape(&exe_dir.display().to_string())
        );
    }
    if !any_todo && !failed {
        rprintln!("[bold green]Everything is up to date.[/bold green]");
    }
    std::process::exit(i32::from(failed));
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: Platform = Platform {
        os: Os::Linux,
        arch: Arch::X86_64,
    };

    fn found(v: &str) -> Current {
        Current::Found(v.to_string())
    }

    #[test]
    fn action_of_a_tool() {
        // older: update; same numbers with a build suffix: up to date
        assert_eq!(
            decide(&found("0.4.0"), Some("0.5.0"), false, 3),
            Action::Update
        );
        assert_eq!(
            decide(&found("0.5.0+g6a82dad"), Some("0.5.0"), false, 3),
            Action::UpToDate
        );
        assert_eq!(
            decide(&found("0.1.0+282-g0301b3e"), Some("0.1.0"), false, 3),
            Action::UpToDate
        );
        // numbers, not strings
        assert_eq!(
            decide(&found("0.9.0"), Some("0.10.0"), false, 3),
            Action::Update
        );
        assert_eq!(
            decide(&found("n9.0-3-gabc"), Some("9.0"), false, 3),
            Action::UpToDate
        );
        assert_eq!(
            decide(&found("0.6.4"), Some("0.6.3"), false, 3),
            Action::Newer
        );
        assert!(!Action::Newer.todo() && !Action::UpToDate.todo());
        // not installed
        assert_eq!(
            decide(&Current::Missing, Some("0.5.0"), false, 3),
            Action::Install
        );
        assert_eq!(decide(&Current::Missing, None, false, 3), Action::Install);
        // latest unknown: always download
        assert_eq!(decide(&found("9.0.2"), None, false, 3), Action::Download);
        assert_eq!(decide(&Current::Unknown, None, false, 3), Action::Download);
        // installed but unreadable, or not a version number: replace
        assert_eq!(
            decide(&Current::Unknown, Some("1.0"), false, 3),
            Action::Update
        );
        assert_eq!(
            decide(&found("git-abc"), Some("1.0"), false, 3),
            Action::Update
        );
    }

    #[test]
    fn only_the_deew_folder_counts_as_installed() {
        // in the PATH only: installed next to deew
        let elsewhere = Current::Elsewhere(Some("7.1".into()));
        assert_eq!(decide(&elsewhere, Some("7.1"), false, 2), Action::Install);
        assert_eq!(elsewhere.text(), "not installed (PATH: 7.1)");
        assert_eq!(Current::Elsewhere(None).text(), "not installed (in PATH)");
        #[cfg(unix)]
        {
            let dir = tempfile::tempdir().unwrap();
            let script = dir.path().join("truehdd");
            std::fs::write(
                &script,
                "#!/bin/sh\necho 'truehdd 0.6.3 (truehd library 0.7.2)'\n",
            )
            .unwrap();
            make_executable(&script).unwrap();
            // next to deew and current: up to date
            let current = installed(dir.path(), "truehdd");
            assert_eq!(current, found("0.6.3"));
            assert_eq!(decide(&current, Some("0.6.3"), false, 3), Action::UpToDate);
            // not there: never `Found`, whatever the PATH holds
            let empty = tempfile::tempdir().unwrap();
            let other = installed(empty.path(), "no_such_tool_xyz");
            assert_eq!(other, Current::Missing);
        }
    }

    #[test]
    fn ffmpeg_is_compared_only_within_its_build_scheme() {
        let btbn = Source::Btbn {
            tag: Some("linux64"),
        };
        assert!(btbn.same_scheme("n9.0.2-982-g836df4e858-2026..."));
        assert!(btbn.same_scheme("n9.0-3-gabc"));
        for other in [
            "7.1",
            "N-123-g4811625b5f-2026",
            "7.1.1-1ubuntu1",
            "n9.0",
            "",
        ] {
            assert!(!btbn.same_scheme(other), "{other}");
        }
        let mac = Source::Url(Some("u".into()));
        assert!(mac.same_scheme("9.0.2-https://www.martin-riedl.de"));
        assert!(!mac.same_scheme("n9.0.2-982-gabc"));
        assert!(!mac.same_scheme("7.1"));
        // a foreign build is never "up to date", even with the same numbers
        let current = Current::Found("9.0.2".into());
        let shown = if btbn.same_scheme("9.0.2") {
            &current
        } else {
            &Current::Unknown
        };
        assert_eq!(decide(shown, Some("9.0"), false, 2), Action::Update);
    }

    #[test]
    fn ffmpeg_builds_compare_major_and_minor() {
        // the `n9.0` FFmpeg-Builds builds are 9.0.x
        let latest = Some("9.0");
        assert_eq!(
            decide(&found("n9.0.2-982-gabc"), latest, false, 2),
            Action::UpToDate
        );
        assert_eq!(
            decide(&found("n8.1.3-5-gabc"), latest, false, 2),
            Action::Update
        );
        assert_eq!(
            decide(&found("n9.1-1-gabc"), latest, false, 2),
            Action::Newer
        );
        let btbn = Source::Btbn {
            tag: Some("linux64"),
        };
        assert_eq!(btbn.depth(), 2);
        assert_eq!(Source::Url(None).depth(), 3);
    }

    #[test]
    fn harletty_fork_needs_its_own_build() {
        let latest = Some("0.9.0-pcr");
        // upstream's 0.9.0 is not the fork's
        assert_eq!(decide(&found("0.9.0"), latest, true, 3), Action::Update);
        assert_eq!(decide(&found("0.8.0"), latest, true, 3), Action::Update);
        assert_eq!(
            decide(&found("0.9.0-pcr"), latest, true, 3),
            Action::UpToDate
        );
        assert_eq!(
            decide(&found("0.9.0-pcr+gabc"), latest, true, 3),
            Action::UpToDate
        );
        assert_eq!(decide(&found("0.10.0"), latest, true, 3), Action::Newer);
        assert_eq!(decide(&Current::Missing, latest, true, 3), Action::Install);
        // the fork is the source of harletty only
        let harletty = jobs(LINUX)
            .into_iter()
            .map(|j| j.source.exact())
            .collect::<Vec<_>>();
        assert_eq!(harletty, [false, true, false, false]);
    }

    /// Network: the real martin-riedl redirect must yield a version.
    #[test]
    #[ignore]
    fn live_macos_latest_version() {
        let platform = Platform {
            os: Os::Darwin,
            arch: Arch::Aarch64,
        };
        let source = Source::Url(macos_url(platform, "ffmpeg"));
        let r = resolve(&agent(), &source, platform).unwrap();
        eprintln!("latest = {:?}", r.latest);
        assert!(r.latest.is_some(), "no version found");
    }

    /// Network: the `latest` release of FFmpeg-Builds must have a stable GPL build for Linux and Windows.
    #[test]
    #[ignore]
    fn live_ffmpeg_builds_latest_version() {
        for os in [Os::Linux, Os::Windows] {
            let platform = Platform {
                os,
                arch: Arch::X86_64,
            };
            let source = Source::Btbn {
                tag: btbn_tag(platform),
            };
            let r = resolve(&agent(), &source, platform).unwrap();
            eprintln!("{os:?}: latest = {:?}", r.latest);
            assert!(r.latest.is_some(), "no stable build for {os:?}");
        }
    }

    #[test]
    fn latest_versions_from_tags_and_urls() {
        assert_eq!(clean_version("v0.6.3").as_deref(), Some("0.6.3"));
        assert_eq!(clean_version("0.9.0").as_deref(), Some("0.9.0"));
        assert_eq!(clean_version("nightly"), None);
        assert_eq!(clean_version(""), None);
        let url = "https://ffmpeg.martin-riedl.de/download/macos/arm64/1789931890_9.0.2/ffmpeg.zip";
        assert_eq!(macos_url_version(url).as_deref(), Some("9.0.2"));
        let relative = "/download/macos/arm64/1795207104_9.1/ffmpeg.zip";
        assert_eq!(macos_url_version(relative).as_deref(), Some("9.1"));
        assert_eq!(
            redirect_version(307, Some(relative)).as_deref(),
            Some("9.1")
        );
        assert_eq!(redirect_version(307, Some(url)).as_deref(), Some("9.0.2"));
        assert_eq!(redirect_version(404, Some(relative)), None);
        assert_eq!(redirect_version(307, None), None);
        assert_eq!(macos_url_version("https://x/ffmpeg.zip"), None);
        assert_eq!(macos_url_version("https://x/a/latest/ffmpeg.zip"), None);
    }

    #[test]
    fn table_shows_current_latest_and_action() {
        let line = |name, current: &str, latest: &str, action| Line {
            name,
            current: current.to_string(),
            latest: latest.to_string(),
            action,
        };
        let items = [
            line("truehdd", "0.6.3", "0.6.3", Action::UpToDate),
            line("harletty", "not installed", "0.9.0-pcr", Action::Install),
            line("ffmpeg", "9.0", "unknown", Action::Download),
        ];
        let plain: Vec<String> = table_lines(&items, false)
            .iter()
            .map(|l| crate::markup::strip(l))
            .collect();
        assert_eq!(
            plain,
            [
                "tool     │ current       │ latest    │ action",
                "truehdd  │ 0.6.3         │ 0.6.3     │ up to date",
                "harletty │ not installed │ 0.9.0-pcr │ install",
                "ffmpeg   │ 9.0           │ unknown   │ download",
            ]
        );
    }

    #[test]
    fn btbn_picks_the_highest_stable_gpl_build() {
        let names = [
            "checksums.sha256",
            "ffmpeg-master-latest-linux64-gpl.tar.xz",
            "ffmpeg-master-latest-win64-gpl.zip",
            "ffmpeg-n8.1-latest-linux64-gpl-8.1.tar.xz",
            "ffmpeg-n8.1-latest-win64-gpl-8.1.zip",
            "ffmpeg-n9.0-latest-linux64-gpl-9.0.tar.xz",
            "ffmpeg-n9.0-latest-linux64-lgpl-9.0.tar.xz",
            "ffmpeg-n9.0-latest-linux64-gpl-shared-9.0.tar.xz",
            "ffmpeg-n9.0-latest-linuxarm64-gpl-9.0.tar.xz",
            "ffmpeg-n9.0-latest-win64-gpl-9.0.zip",
            "ffmpeg-n9.0-latest-win64-gpl-shared-9.0.zip",
            "ffmpeg-n9.0-latest-winarm64-gpl-9.0.zip",
            "ffmpeg-n10.0-latest-win64-lgpl-10.0.zip",
        ];
        assert_eq!(
            pick_btbn(&names, "linux64"),
            Some("ffmpeg-n9.0-latest-linux64-gpl-9.0.tar.xz")
        );
        assert_eq!(
            pick_btbn(&names, "win64"),
            Some("ffmpeg-n9.0-latest-win64-gpl-9.0.zip")
        );
        // numeric comparison: 10.0 beats 9.0
        let more = [
            "ffmpeg-n9.0-latest-win64-gpl-9.0.zip",
            "ffmpeg-n10.0-latest-win64-gpl-10.0.zip",
            "ffmpeg-n10.0-latest-linux64-gpl-10.0.tar.xz",
        ];
        assert_eq!(
            pick_btbn(&more, "win64"),
            Some("ffmpeg-n10.0-latest-win64-gpl-10.0.zip")
        );
        assert_eq!(
            pick_btbn(&["ffmpeg-master-latest-win64-gpl.zip"], "win64"),
            None
        );
        assert_eq!(pick_btbn(&[], "win64"), None);
    }

    #[test]
    fn btbn_platform_tags() {
        assert_eq!(btbn_tag(LINUX), Some("linux64"));
        let win = Platform {
            os: Os::Windows,
            arch: Arch::X86_64,
        };
        assert_eq!(btbn_tag(win), Some("win64"));
        let arm = Platform {
            os: Os::Linux,
            arch: Arch::Aarch64,
        };
        assert_eq!(btbn_tag(arm), None);
        let mac = Platform {
            os: Os::Darwin,
            arch: Arch::Aarch64,
        };
        assert_eq!(btbn_tag(mac), None);
    }

    #[test]
    fn truehdd_and_dee_shim_assets_per_platform() {
        let truehdd = [
            "truehdd-0.6.2-aarch64-unknown-linux-musl.tar.gz",
            "truehdd-0.6.2-universal-macOS.zip",
            "truehdd-0.6.2-universal-macOS.zip.sha256",
            "truehdd-0.6.2-x86_64-pc-windows-msvc.zip",
            "truehdd-0.6.2-x86_64-pc-windows-msvc.zip.sha256",
            "truehdd-0.6.2-x86_64-unknown-linux-gnu.tar.gz",
            "truehdd-0.6.2-x86_64-unknown-linux-gnu.tar.gz.sha256",
            "truehdd-0.6.2-x86_64-unknown-linux-musl.tar.gz",
            "truehdd-0.6.2-x86_64-unknown-linux-musl.tar.gz.sha256",
        ];
        let shim = [
            "dee-shim-0.1.0-294c9d1-linux-x86_64.tar.gz",
            "dee-shim-0.1.0-294c9d1-macos-x86_64.tar.gz",
            "dee-shim-0.1.0-294c9d1-windows-x86_64.zip",
        ];
        let win = Platform {
            os: Os::Windows,
            arch: Arch::X86_64,
        };
        let mac_arm = Platform {
            os: Os::Darwin,
            arch: Arch::Aarch64,
        };
        let mac_intel = Platform {
            os: Os::Darwin,
            arch: Arch::X86_64,
        };
        let pick = |names: &[&'static str], suffix: Option<&str>| {
            suffix.and_then(|s| pick_suffix(names, "", s))
        };
        assert_eq!(
            pick(&truehdd, truehdd_suffix(LINUX)),
            Some("truehdd-0.6.2-x86_64-unknown-linux-gnu.tar.gz")
        );
        assert_eq!(
            pick(&truehdd, truehdd_suffix(win)),
            Some("truehdd-0.6.2-x86_64-pc-windows-msvc.zip")
        );
        for mac in [mac_arm, mac_intel] {
            assert_eq!(
                pick(&truehdd, truehdd_suffix(mac)),
                Some("truehdd-0.6.2-universal-macOS.zip")
            );
            assert_eq!(
                pick(&shim, dee_shim_suffix(mac)),
                Some("dee-shim-0.1.0-294c9d1-macos-x86_64.tar.gz")
            );
        }
        assert_eq!(
            pick(&shim, dee_shim_suffix(LINUX)),
            Some("dee-shim-0.1.0-294c9d1-linux-x86_64.tar.gz")
        );
        assert_eq!(
            pick(&shim, dee_shim_suffix(win)),
            Some("dee-shim-0.1.0-294c9d1-windows-x86_64.zip")
        );
        let other = Platform {
            os: Os::Linux,
            arch: Arch::Aarch64,
        };
        assert_eq!(truehdd_suffix(other), None);
        assert_eq!(dee_shim_suffix(other), None);
    }

    #[test]
    fn harletty_assets_per_platform() {
        let pick = |names: &[&'static str], platform| {
            pick_first_suffix(names, HARLETTY_PREFIX, harletty_suffixes(platform))
        };
        let win = Platform {
            os: Os::Windows,
            arch: Arch::X86_64,
        };
        let mac = |arch| Platform {
            os: Os::Darwin,
            arch,
        };
        // the fork: universal macOS build
        let fork = [
            "harletty-bridge-v0.9.0-linux-x86_64.zip",
            "harletty-bridge-v0.9.0-macos-universal.zip",
            "harletty-bridge-v0.9.0-windows-x86_64.zip",
            "harletty-cli-v0.9.0-linux-x86_64.zip",
            "harletty-cli-v0.9.0-macos-universal.zip",
            "harletty-cli-v0.9.0-windows-x86_64.zip",
        ];
        assert_eq!(
            pick(&fork, LINUX),
            Some("harletty-cli-v0.9.0-linux-x86_64.zip")
        );
        assert_eq!(
            pick(&fork, win),
            Some("harletty-cli-v0.9.0-windows-x86_64.zip")
        );
        for arch in [Arch::Aarch64, Arch::X86_64] {
            assert_eq!(
                pick(&fork, mac(arch)),
                Some("harletty-cli-v0.9.0-macos-universal.zip")
            );
        }
        // upstream: arm64 only, Intel has no build
        let upstream = [
            "harletty-bridge-v0.9.0-macos-arm64.zip",
            "harletty-cli-v0.9.0-linux-x86_64.zip",
            "harletty-cli-v0.9.0-macos-arm64.zip",
            "harletty-cli-v0.9.0-windows-x86_64.zip",
        ];
        assert_eq!(
            pick(&upstream, mac(Arch::Aarch64)),
            Some("harletty-cli-v0.9.0-macos-arm64.zip")
        );
        assert_eq!(pick(&upstream, mac(Arch::X86_64)), None);
        // universal wins over arm64 when both exist
        let both = [
            "harletty-cli-v0.9.0-macos-arm64.zip",
            "harletty-cli-v0.9.0-macos-universal.zip",
        ];
        assert_eq!(
            pick(&both, mac(Arch::Aarch64)),
            Some("harletty-cli-v0.9.0-macos-universal.zip")
        );
        // no arm64 Linux or Windows
        for (os, arch) in [
            (Os::Linux, Arch::Aarch64),
            (Os::Windows, Arch::Aarch64),
            (Os::Other, Arch::X86_64),
        ] {
            assert!(harletty_suffixes(Platform { os, arch }).is_empty());
        }
        // the plugin archives are never taken, even when they come first
        let bridges = [
            "harletty-bridge-v0.9.0-linux-x86_64.zip",
            "harletty-bridge-v0.9.0-macos-arm64.zip",
            "harletty-bridge-v0.9.0-macos-universal.zip",
            "harletty-bridge-v0.9.0-windows-x86_64.zip",
        ];
        for platform in [LINUX, win, mac(Arch::Aarch64), mac(Arch::X86_64)] {
            assert_eq!(pick(&bridges, platform), None);
        }
    }

    #[test]
    fn tools_without_a_build_are_skipped_not_failed() {
        let mac_intel = Platform {
            os: Os::Darwin,
            arch: Arch::X86_64,
        };
        // every tool has a (possibly universal) build on Intel Macs
        assert!(!jobs(mac_intel).iter().any(|j| j.source.unavailable()));
        assert!(!jobs(LINUX).iter().any(|j| j.source.unavailable()));
        let arm_linux = Platform {
            os: Os::Linux,
            arch: Arch::Aarch64,
        };
        assert!(
            jobs(arm_linux)
                .iter()
                .filter(|j| j.source.unavailable())
                .count()
                >= 3
        );
        assert!(Source::Url(None).unavailable() && !Source::Url(Some("u".into())).unavailable());
        assert!(Source::Btbn { tag: None }.unavailable());
        // only a real failure counts
        assert_eq!(verdict(Status::Skipped, None), Verdict::Skipped);
        assert_eq!(verdict(Status::Done, Some(Ok(()))), Verdict::Saved);
        assert_eq!(
            verdict(Status::Failed, Some(Err("x".into()))),
            Verdict::Failed(Some("x".into()))
        );
        assert_eq!(verdict(Status::Failed, None), Verdict::Failed(None));
    }

    #[test]
    fn skipped_rows_have_no_bar() {
        let wide = row_lines("harletty", Status::Skipped, None, 3.0, 100, false);
        assert_eq!(wide, ["harletty │ not available"]);
        let narrow = row_lines("harletty", Status::Skipped, None, 3.0, 60, false);
        assert_eq!(narrow, ["harletty │ not available"]);
        assert_eq!(overall_fraction(Status::Skipped, 0, Some(5)), None);
    }

    #[test]
    fn macos_urls_follow_the_architecture() {
        let arm = Platform {
            os: Os::Darwin,
            arch: Arch::Aarch64,
        };
        let intel = Platform {
            os: Os::Darwin,
            arch: Arch::X86_64,
        };
        assert_eq!(
            macos_url(arm, "ffmpeg").as_deref(),
            Some("https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip")
        );
        assert_eq!(
            macos_url(intel, "ffprobe").as_deref(),
            Some("https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffprobe.zip")
        );
    }

    #[test]
    fn progress_maps_download_to_90_and_unpacking_to_the_rest() {
        let f = |s, d, t| overall_fraction(s, d, t).unwrap();
        assert_eq!(f(Status::Downloading, 0, Some(200)), 0.0);
        assert!((f(Status::Downloading, 100, Some(200)) - 0.45).abs() < 1e-12);
        assert!((f(Status::Downloading, 200, Some(200)) - 0.9).abs() < 1e-12);
        assert!((f(Status::Unpacking, 0, Some(50)) - 0.9).abs() < 1e-12);
        assert!((f(Status::Unpacking, 25, Some(50)) - 0.95).abs() < 1e-12);
        assert!((f(Status::Unpacking, 50, Some(50)) - 1.0).abs() < 1e-12);
        assert!((f(Status::Unpacking, 0, Some(0)) - 1.0).abs() < 1e-12);
        assert_eq!(f(Status::Done, 0, None), 1.0);
        // more bytes than announced never passes the end of the phase
        assert!((f(Status::Downloading, 300, Some(200)) - 0.9).abs() < 1e-12);
        // unknown total: pulsing bar
        assert_eq!(overall_fraction(Status::Downloading, 5, None), None);
    }

    #[test]
    fn rows_without_color() {
        let bar = |n: usize| "━".repeat(n);
        let row =
            |name, status, fraction, secs| row_lines(name, status, fraction, secs, 100, false);
        assert_eq!(
            row("truehdd", Status::Unpacking, Some(0.95), 0.0),
            [format!("truehdd  │ unpacking...   │ {}  95.00%", bar(19))]
        );
        assert_eq!(
            row("ffmpeg", Status::Downloading, Some(0.75), 0.0),
            [format!(
                "ffmpeg   │ downloading... │ {}{} 75.00%",
                bar(15),
                " ".repeat(5)
            )]
        );
        assert_eq!(
            row("dee_shim", Status::Done, Some(1.0), 60.0),
            [format!("dee_shim │ done           │ {} 100%", bar(20))]
        );
        assert_eq!(
            row("ffprobe", Status::Failed, Some(0.5), 60.0),
            [format!(
                "ffprobe  │ failed         │ {}{} 50.00%",
                bar(10),
                " ".repeat(10)
            )]
        );
    }

    #[test]
    fn rows_show_the_remaining_time_after_5_seconds() {
        let row = |secs| row_lines("ffmpeg", Status::Downloading, Some(0.5), secs, 100, false);
        assert!(row(4.9)[0].ends_with(" 50.00%"));
        assert!(row(10.0)[0].ends_with(" 50.00% - ~0:10 left"));
    }

    #[test]
    fn rows_get_two_lines_below_80_columns() {
        let bar = |n: usize| "━".repeat(n);
        assert_eq!(
            row_lines("dee_shim", Status::Done, Some(1.0), 0.0, 79, false),
            ["dee_shim │ done".to_string(), format!("{} 100%", bar(20))]
        );
        assert_eq!(
            row_lines("ffmpeg", Status::Downloading, Some(0.5), 10.0, 40, false),
            [
                "ffmpeg   │ downloading...".to_string(),
                // 40 columns: a 17 cell bar, half of it is 8.5 cells
                format!("{}╸{} 50.00% - ~0:10 left", bar(8), " ".repeat(8))
            ]
        );
        assert_eq!(
            row_lines("ffmpeg", Status::Done, Some(1.0), 0.0, 80, false).len(),
            1
        );
    }

    #[test]
    fn row_names_are_bold_cyan() {
        let line = &row_lines("ffmpeg", Status::Done, Some(1.0), 0.0, 100, true)[0];
        assert!(line.starts_with("\x1b[1;36mffmpeg\x1b[0m   "));
    }

    #[test]
    fn url_file_names() {
        let url = "https://ffmpeg.martin-riedl.de/download/macos/arm64/1789931890_9.0.2/ffmpeg.zip";
        assert_eq!(url_file_name(url), "ffmpeg.zip");
        assert_eq!(url_file_name(&format!("{url}?x=a/b#frag")), "ffmpeg.zip");
        assert_eq!(url_file_name("ffmpeg.zip"), "ffmpeg.zip");
    }

    #[test]
    fn sha256_next_to_final_url() {
        let url = "https://ffmpeg.martin-riedl.de/download/macos/arm64/1789931890_9.0.2/ffmpeg.zip";
        let hash = "c8ed4c4e6978a03c485edbfe4e0a5dc2380f8a30bba5150531b31b094492d924";
        let text = format!("{hash}  ffmpeg.zip\n");
        assert_eq!(parse_sha256(&text, url_file_name(url)), Some(hash.into()));
        assert_eq!(parse_sha256(&text, ""), None);
    }

    #[test]
    fn sha256_files() {
        let hash = "01631f714e0083fe70b9b4d7e274e3f7da4c082566b4883204da34b1098c65d3";
        assert_eq!(parse_sha256(hash, "x.zip").as_deref(), Some(hash));
        assert_eq!(
            parse_sha256(&format!("{hash}\n"), "x.zip").as_deref(),
            Some(hash)
        );
        assert_eq!(
            parse_sha256(&format!("{hash}  x.zip\n"), "x.zip").as_deref(),
            Some(hash)
        );
        assert_eq!(
            parse_sha256(&format!("{hash} *x.zip"), "x.zip").as_deref(),
            Some(hash)
        );
        let upper = hash.to_ascii_uppercase();
        assert_eq!(
            parse_sha256(&format!("{upper}  x.zip"), "x.zip").as_deref(),
            Some(hash)
        );
        let other = "f".repeat(64);
        let list = format!("{other}  a.zip\n{hash}  b.zip\n");
        assert_eq!(parse_sha256(&list, "b.zip").as_deref(), Some(hash));
        assert_eq!(
            parse_sha256(&list, "a.zip").as_deref(),
            Some(other.as_str())
        );
        assert_eq!(parse_sha256(&list, "c.zip"), None);
        assert_eq!(parse_sha256("not a hash  x.zip", "x.zip"), None);
        assert_eq!(parse_sha256("", "x.zip"), None);
    }

    #[test]
    fn archive_types() {
        assert_eq!(Archive::of("a.tar.gz"), Some(Archive::TarGz));
        assert_eq!(Archive::of("a.tar.xz"), Some(Archive::TarXz));
        assert_eq!(Archive::of("a.zip"), Some(Archive::Zip));
        assert_eq!(Archive::of("a.7z"), None);
    }

    #[test]
    fn asset_plan_prefers_the_sidecar_checksum() {
        let hash = "a".repeat(64);
        let asset = |name: &str, digest: Option<String>| Asset {
            name: name.to_string(),
            url: format!("https://x/{name}"),
            digest,
        };
        let assets = vec![
            asset("t.zip", Some(format!("sha256:{hash}"))),
            asset("t.zip.sha256", None),
            asset("u.zip", Some(format!("sha256:{hash}"))),
            asset("v.zip", None),
        ];
        let plan = plan_for_asset(&assets, &assets[0], None).unwrap();
        assert!(matches!(plan.checksum, Checksum::Url { .. }));
        let plan = plan_for_asset(&assets, &assets[2], None).unwrap();
        assert!(matches!(&plan.checksum, Checksum::Known(h) if *h == hash));
        let plan = plan_for_asset(&assets, &assets[3], None).unwrap();
        assert!(matches!(plan.checksum, Checksum::None));
    }
}
