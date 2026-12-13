//! Informational commands: `-lb`, `-pl` and `-cl`.

use crate::config::{self, DdpAtmosMode, DdpMode, DefaultBitrates, DefaultModes, Paths};
use crate::data::{ErrorKind, LOGOS, allowed_bitrates};
use crate::error::{escape, print_exit};
use crate::live::Live;
use crate::markup::{balanced, color_enabled, render};
use crate::rprintln;
use crate::summary::version_cell;
use crate::tools;
use crate::util::find_closest_allowed;
use base64::Engine;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use unicode_width::UnicodeWidthChar;

const CHANGELOG_URL: &str = "https://api.github.com/repos/pcrlnd/deew/contents/changelog.md";

/// The tools whose `--help` tells the DEE version, the first one that exists
/// is asked.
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

/// Shown for a tool whose probe has not finished.
const PENDING: &str = "[dim]…[/dim]";

/// Version and path of deew-gui and deew-web.
pub type AppRows = [(tools::Version, Option<String>); 2];

/// [`version_lines`] while the probes are still running: a tool without a
/// result (`None`) shows a placeholder and no path, and does not count for
/// the width of the version column.
pub fn partial_version_lines(
    versions: &[Option<tools::Version>; 6],
    paths: &[Option<String>; 6],
    apps: &AppRows,
    exe: Option<&str>,
) -> Vec<String> {
    // deew-gui and deew-web come right after deew
    let versions: Vec<Option<tools::Version>> = apps
        .iter()
        .map(|(v, _)| Some(v.clone()))
        .chain(versions.iter().cloned())
        .collect();
    let paths: Vec<Option<String>> = apps
        .iter()
        .map(|(_, p)| p.clone())
        .chain(paths.iter().cloned())
        .collect();
    let own = env!("CARGO_PKG_VERSION");
    let found = |i: usize| {
        paths[i].is_some()
            && versions[i]
                .as_ref()
                .is_some_and(|v| *v != tools::Version::NotFound)
    };
    let plain: Vec<usize> = versions
        .iter()
        .map(|v| v.as_ref().map_or(0, |v| v.text().chars().count()))
        .collect();
    // the paths start two columns after the longest version that has one
    let own_width = if exe.is_some() {
        own.chars().count()
    } else {
        0
    };
    let column = (0..versions.len())
        .filter(|&i| found(i))
        .map(|i| plain[i])
        .max()
        .unwrap_or(0)
        .max(own_width)
        + 2;
    let own_path = match exe {
        Some(exe) => format!(
            "{}[not bold white]{}[/not bold white]",
            " ".repeat(column - own.chars().count()),
            escape(exe)
        ),
        None => String::new(),
    };
    let mut lines = vec![format!(
        "[bold cyan]{:<9}[/bold cyan][not bold white]{own}[/not bold white]{own_path}",
        "deew"
    )];
    let labels = [
        "deew-gui", "deew-web", "DEE", "truehdd", "harletty", "dee_shim", "ffmpeg", "ffprobe",
    ];
    for (i, label) in labels.into_iter().enumerate() {
        let cell = versions[i]
            .as_ref()
            .map_or(PENDING.to_string(), version_cell);
        let path = match &paths[i] {
            Some(path) if found(i) => format!(
                "{}[not bold white]{}[/not bold white]",
                " ".repeat(column - plain[i]),
                escape(path)
            ),
            _ => String::new(),
        };
        lines.push(format!(
            "[bold cyan]{label:<9}[/bold cyan][not bold white]{}[/not bold white]{path}",
            balanced(&cell)
        ));
    }
    lines
}

/// `-v`: print the version and the versions of the tools (probed at the same
/// time, a missing tool just shows as not found).
pub fn print_version() -> ! {
    let paths = config::Paths::resolve();
    let (cwd, exe_dir) = (std::env::current_dir().unwrap_or_default(), &paths.exe_dir);
    let dee = DEE_TOOLS
        .iter()
        .find_map(|tool| tools::dee_tool(tool, &cwd, exe_dir));
    let truehdd = tools::find_truehdd(exe_dir, &cwd);
    let harletty = tools::find_harletty(exe_dir, &cwd);
    let shim = tools::find_shim(&cwd, exe_dir);
    // the programs that would run
    let program = |name: &str| tools::find_program(name, exe_dir, &cwd).unwrap_or(name.to_string());
    let (ffmpeg, ffprobe) = (program("ffmpeg"), program("ffprobe"));
    let dee_dir = dee.as_deref().and_then(|tool| {
        let parent = Path::new(tool).parent()?;
        Some(parent.to_string_lossy().into_owned())
    });
    let paths = [
        dee_dir,
        truehdd.clone(),
        harletty.clone(),
        shim.as_ref().map(|shim| shim.run.clone()),
        Some(ffmpeg.clone()),
        Some(ffprobe.clone()),
    ];
    let exe = std::env::current_exe().ok().map(|exe| {
        let exe = exe.canonicalize().unwrap_or(exe);
        let text = exe.to_string_lossy().into_owned();
        // Windows canonical paths come with a verbatim prefix
        match text.strip_prefix(r"\\?\") {
            Some(plain) => plain.to_string(),
            None => text,
        }
    });
    let apps = crate::update::installed_apps(exe_dir);
    let results: Arc<Mutex<[Option<tools::Version>; 6]>> = Arc::default();
    let live = {
        let (results, paths, apps, exe) =
            (results.clone(), paths.clone(), apps.clone(), exe.clone());
        let color = color_enabled();
        Live::new(move |_| {
            let known = results.lock().expect("versions").clone();
            partial_version_lines(&known, &paths, &apps, exe.as_deref())
                .iter()
                .map(|line| render(line, color))
                .collect()
        })
    };
    live.redraw();
    tools::probe_versions_each(
        dee.as_deref(),
        truehdd.as_deref(),
        harletty.as_deref(),
        shim.as_ref(),
        &ffmpeg,
        &ffprobe,
        |index, version| {
            results.lock().expect("versions")[index] = Some(version);
            live.redraw();
        },
    );
    if live.is_hidden() {
        live.finish(false);
        let known = results.lock().expect("versions").clone();
        for line in partial_version_lines(&known, &paths, &apps, exe.as_deref()) {
            rprintln!("{}", line);
        }
    } else {
        live.finish(true);
    }
    std::process::exit(0);
}

/// Widest line of `-lb`, in visible characters, on a wide terminal.
const BITRATE_LINE_WIDTH: usize = 78;

/// Lay out `items` (markup, visible width) after `prefix` (markup, visible
/// width), separated by ", ". A line, including the trailing comma, is at
/// most `max` visible characters wide; the continuation lines are indented to
/// the column where the values start.
pub fn wrap_items(
    prefix: &str,
    prefix_width: usize,
    items: &[(String, usize)],
    max: usize,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = prefix.to_string();
    let mut width = prefix_width;
    let mut first = true;
    for (i, (markup, w)) in items.iter().enumerate() {
        let comma = usize::from(i + 1 < items.len());
        // the separating space needs one more column
        let needed = w + comma + usize::from(!first);
        if !first && width + needed > max {
            lines.push(line);
            line = " ".repeat(prefix_width);
            width = prefix_width;
            first = true;
        }
        if !first {
            line.push(' ');
            width += 1;
        }
        line.push_str(markup);
        width += w;
        if comma == 1 {
            line.push_str("[white],[/white]");
            width += 1;
        }
        first = false;
    }
    lines.push(line);
    lines
}

/// A node of the `-lb` tree.
enum Node {
    Leaf {
        label: &'static str,
        /// The `--ddp-mode` / `--ddp-atmos-mode` value that is the default.
        default_mode: bool,
        table: &'static str,
        /// The configured default bitrate.
        default: i64,
        /// All rates need dee_shim.
        blue: bool,
    },
    Parent {
        label: &'static str,
        children: Vec<Node>,
    },
}

fn leaf(label: &'static str, table: &'static str, default: i64) -> Node {
    Node::Leaf {
        label,
        default_mode: false,
        table,
        default,
        blue: false,
    }
}

fn mode_leaf(label: &'static str, table: &'static str, default: i64, default_mode: bool) -> Node {
    Node::Leaf {
        label,
        default_mode,
        table,
        default,
        blue: table.starts_with("ddp_atmos") || table == "ddp_71",
    }
}

fn render_nodes(nodes: &[Node], prefix: &str, width: usize, lines: &mut Vec<String>) {
    const DEFAULT: &str = " (default)";
    let label_width = nodes
        .iter()
        .filter_map(|n| match n {
            Node::Leaf {
                label,
                default_mode,
                ..
            } => Some(label.len() + if *default_mode { DEFAULT.len() } else { 0 }),
            Node::Parent { .. } => None,
        })
        .max()
        .unwrap_or(0);
    for (i, node) in nodes.iter().enumerate() {
        let last = i + 1 == nodes.len();
        let connector = if last { "└─ " } else { "├─ " };
        let cont = if last { "   " } else { "│  " };
        match node {
            Node::Parent { label, children } => {
                lines.push(format!(
                    "{prefix}{connector}[bold magenta]{label}[/bold magenta]:"
                ));
                render_nodes(children, &format!("{prefix}{cont}"), width, lines);
            }
            Node::Leaf {
                label,
                default_mode,
                table,
                default,
                blue,
            } => {
                let list = allowed_bitrates(table);
                let closest = find_closest_allowed(*default, list);
                let items: Vec<(String, usize)> = list
                    .iter()
                    .map(|b| {
                        let width = b.to_string().len();
                        let value = if *blue {
                            format!("[bold bright_blue]{b}[/bold bright_blue]")
                        } else {
                            format!("[bold color(231)]{b}[/bold color(231)]")
                        };
                        if *b == closest {
                            (
                                format!("{value}[color(231)]{DEFAULT}[/color(231)]"),
                                width + DEFAULT.len(),
                            )
                        } else {
                            (value, width)
                        }
                    })
                    .collect();
                let suffix = if *default_mode { DEFAULT } else { "" };
                let used = label.len() + suffix.len();
                let pad = " ".repeat(label_width - used + 1);
                let head = format!("{prefix}{connector}");
                let head_width = head.chars().count();
                let line_prefix =
                    format!("{head}[bold magenta]{label}[/bold magenta]{suffix}:{pad}");
                let prefix_width = head_width + label_width + 2;
                let mut wrapped = wrap_items(&line_prefix, prefix_width, &items, width);
                let indent = format!("{prefix}{cont}");
                let blank = " ".repeat(head_width);
                for line in wrapped.iter_mut().skip(1) {
                    if let Some(rest) = line.strip_prefix(&blank) {
                        *line = format!("{indent}{rest}");
                    }
                }
                lines.extend(wrapped);
            }
        }
    }
}

/// The lines of `-lb`, with the configured default bitrates and modes
/// marked. The rates that need dee_shim are blue.
pub fn bitrate_lines(d: &DefaultBitrates, modes: &DefaultModes, width: usize) -> Vec<String> {
    let groups = [
        (
            "DD",
            vec![
                leaf("1.0", "dd_10", d.dd_1_0),
                leaf("2.0", "dd_20", d.dd_2_0),
                leaf("5.1", "dd_51", d.dd_5_1),
            ],
        ),
        (
            "DDP",
            vec![
                leaf("1.0", "ddp_10", d.ddp_1_0),
                leaf("2.0", "ddp_20", d.ddp_2_0),
                leaf("5.1", "ddp_51", d.ddp_5_1),
                Node::Parent {
                    label: "7.1 (--ddp-mode)",
                    children: vec![
                        mode_leaf(
                            "standard",
                            "ddp_71",
                            d.ddp_7_1_standard,
                            modes.ddp == DdpMode::Standard,
                        ),
                        mode_leaf(
                            "bluray",
                            "ddp_71_bluray",
                            d.ddp_7_1_bluray,
                            modes.ddp == DdpMode::Bluray,
                        ),
                    ],
                },
                Node::Parent {
                    label: "Atmos (--ddp-atmos-mode)",
                    children: vec![
                        mode_leaf(
                            "streaming",
                            "ddp_atmos_streaming",
                            d.ddp_atmos_streaming,
                            modes.ddp_atmos == DdpAtmosMode::Streaming,
                        ),
                        mode_leaf(
                            "standard",
                            "ddp_atmos_standard",
                            d.ddp_atmos_standard,
                            modes.ddp_atmos == DdpAtmosMode::Standard,
                        ),
                        mode_leaf(
                            "bluray",
                            "ddp_atmos_bluray",
                            d.ddp_atmos_bluray,
                            modes.ddp_atmos == DdpAtmosMode::Bluray,
                        ),
                    ],
                },
            ],
        ),
        (
            "AC4",
            vec![
                leaf("2.0", "ac4_20", d.ac4_2_0),
                leaf("5.1", "ac4_51", d.ac4_5_1),
                leaf("Atmos", "ac4_atmos", d.ac4_atmos),
                leaf("IMS", "ac4_ims", d.ac4_ims),
            ],
        ),
        ("AAC", vec![leaf("2.0", "aac_20", d.aac_2_0)]),
    ];
    let mut lines = Vec::new();
    for (name, nodes) in &groups {
        lines.push(format!("[bold magenta]{name}[/bold magenta]:"));
        render_nodes(nodes, "", width, &mut lines);
    }
    lines.push("[bold bright_blue]blue[/bold bright_blue]: uses dee_shim".to_string());
    lines
}

pub fn list_bitrates(paths: &Paths) -> ! {
    let (bitrates, modes) = config::default_values(paths);
    let width = BITRATE_LINE_WIDTH.min(crate::term::console_width().saturating_sub(2));
    for line in bitrate_lines(&bitrates, &modes, width) {
        rprintln!("{}", line);
    }
    std::process::exit(0);
}

pub fn print_logos() -> ! {
    for (i, logo) in LOGOS.iter().enumerate() {
        rprintln!("logo {}:\n{}", i + 1, logo);
    }
    std::process::exit(0);
}

/// Keep the last 10 CLI entries of the reversed changelog (so the 10 oldest
/// entries of the file, newest of those first), split into lines like the
/// Python version. The `# deew-gui/web` entries are dropped first.
pub fn changelog_lines(content: &str) -> Vec<&str> {
    let mut entries: Vec<&str> = content
        .split("\n\n")
        .filter(|e| !e.starts_with("# deew-gui/web"))
        .collect();
    entries.reverse();
    let start = entries.len().saturating_sub(10);
    let kept = &entries[start..];
    let mut lines = Vec::new();
    for (i, entry) in kept.iter().enumerate() {
        if i > 0 {
            // the "\n\n" separator between entries
            lines.push("");
        }
        lines.extend(entry.split('\n'));
    }
    lines
}

/// A civil date: year, month, day.
pub(crate) type Date = (i64, u32, u32);

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn days_from_civil((y, m, d): Date) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The current UTC date.
pub(crate) fn today_utc() -> Date {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// `2026.11.29.` -> (2026, 11, 29)
fn parse_heading_date(text: &str) -> Option<Date> {
    let mut it = text.strip_suffix('.')?.split('.');
    let y = it.next()?.parse::<i64>().ok()?;
    let m = it.next()?.parse::<u32>().ok()?;
    let d = it.next()?.parse::<u32>().ok()?;
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

/// `today`, `yesterday`, `N days ago`, ... for a date `today` is after;
/// None for today's future.
pub(crate) fn age_text(date: Date, today: Date) -> Option<String> {
    let days = days_from_civil(today) - days_from_civil(date);
    Some(match days {
        i64::MIN..=-1 => return None,
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        2..=13 => format!("{days} days ago"),
        14..=59 => format!("{} weeks ago", days / 7),
        60..=729 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    })
}

/// Markup of a `# deew X - date:` / `# deew-gui/web X - date:` heading
/// (None for any other heading): name and version bold cyan (magenta for
/// the GUI/web), the date (and age, when `today` is given) dim grey.
fn heading_markup(line: &str, today: Option<Date>) -> Option<String> {
    let text = line.strip_prefix("# ")?.trim_end();
    let text = text.strip_suffix(':').unwrap_or(text);
    let (head, date) = match text.split_once(" - ") {
        Some((head, date)) => (head, Some(date)),
        None => (text, None),
    };
    let color = if head.starts_with("deew-gui/web ") {
        "magenta"
    } else if head.starts_with("deew ") {
        "cyan"
    } else {
        return None;
    };
    let mut out = format!("[bold {color}]{}[/bold {color}]", escape(head));
    if let Some(date) = date {
        let mut grey = format!(" - {}", escape(date));
        let age = today
            .zip(parse_heading_date(date))
            .and_then(|(today, date)| age_text(date, today));
        if let Some(age) = age {
            grey.push_str(&format!(" ({age})"));
        }
        out.push_str(&format!("[color(240)]{grey}[/color(240)]"));
    }
    Some(out)
}

fn markup_raw(line: &str, today: Option<Date>) -> String {
    let mut line = match heading_markup(line, today) {
        Some(h) => h,
        None => escape(line),
    };
    if line.starts_with("# ") {
        line = format!(
            "[bold color(231)]{}[/bold color(231)]",
            line.replace("# ", "")
        );
    }
    let mut out = String::with_capacity(line.len());
    let mut open = false;
    for c in line.chars() {
        if c == '`' {
            out.push_str(if open {
                "[/bold yellow]"
            } else {
                "[bold yellow]"
            });
            open = !open;
        } else {
            out.push(c);
        }
    }
    format!("[not bold white]{out}[/not bold white]")
}

/// Columns the text of a line starts at (after the indent and a `- `, `* `
/// or `1. ` list marker).
fn hanging_indent(line: &str) -> usize {
    let rest = line.trim_start_matches(' ');
    let lead = line.len() - rest.len();
    let marker = if rest.starts_with("- ") || rest.starts_with("* ") {
        2
    } else {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with(". ") {
            digits + 2
        } else {
            0
        }
    };
    lead + marker
}

/// Display width of raw text, not counting the backticks (never printed).
fn raw_width(s: &str) -> usize {
    s.chars()
        .filter(|&c| c != '`')
        .map(|c| c.width().unwrap_or(0))
        .sum()
}

/// Wrap one raw line at spaces to `width` columns, continuation lines
/// indented by the hanging indent. A word wider than `width` stays whole.
fn wrap_raw(line: &str, width: usize) -> Vec<String> {
    if raw_width(line) <= width {
        return vec![line.to_string()];
    }
    let hang = hanging_indent(line);
    let indent = " ".repeat(hang);
    let mut words = line[hang.min(line.len())..].split(' ');
    let mut cur = line[..hang.min(line.len())].to_string();
    let mut cur_width = hang;
    let mut has_word = false;
    let mut lines = Vec::new();
    // The leading indent and marker belong to the first word.
    if let Some(first) = words.next() {
        cur.push_str(first);
        cur_width += raw_width(first);
        has_word = true;
    }
    for word in words {
        let w = raw_width(word);
        if cur_width + 1 + w > width && has_word {
            lines.push(std::mem::replace(&mut cur, indent.clone()));
            cur_width = hang;
            cur.push_str(word);
            cur_width += w;
        } else {
            cur.push(' ');
            cur.push_str(word);
            cur_width += 1 + w;
        }
    }
    lines.push(cur);
    lines
}

/// The printable markup lines of the changelog, long lines wrapped to
/// `width` columns. A code span split over lines is closed at the end of
/// each piece and reopened at the start of the next.
pub fn changelog_wrapped(content: &str, width: usize) -> Vec<String> {
    wrap_lines(&changelog_lines(content), width, None)
}

/// Like `changelog_wrapped` for a list of changelog paragraphs (heading and
/// entries, separated by `\n`), with a blank line between them.
pub(crate) fn paragraphs_wrapped(
    paragraphs: &[&str],
    width: usize,
    today: Option<Date>,
) -> Vec<String> {
    let mut lines = Vec::new();
    for (i, paragraph) in paragraphs.iter().enumerate() {
        if i > 0 {
            lines.push("");
        }
        lines.extend(paragraph.split('\n'));
    }
    wrap_lines(&lines, width, today)
}

pub(crate) fn changelog_width_now() -> usize {
    changelog_width(crate::term::console_width())
}

fn wrap_lines(lines: &[&str], width: usize, today: Option<Date>) -> Vec<String> {
    let mut out = Vec::new();
    for &line in lines {
        if line.starts_with("# ") {
            out.push(markup_raw(line.strip_suffix('\\').unwrap_or(line), today));
            continue;
        }
        let line = line.strip_suffix('\\').unwrap_or(line);
        let mut open = false;
        for piece in wrap_raw(line, width) {
            let mut text = String::new();
            let body = piece.trim_start_matches(' ');
            text.push_str(&piece[..piece.len() - body.len()]);
            if open {
                text.push('`');
            }
            text.push_str(body);
            if piece.chars().filter(|&c| c == '`').count() % 2 == 1 {
                open = !open;
            }
            if open {
                text.push('`');
            }
            out.push(markup_raw(&text, None));
        }
    }
    out
}

pub(crate) fn fetch_changelog() -> Result<String, String> {
    let agent: ureq::Agent = crate::get_tools::agent_config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let mut response = agent
        .get(CHANGELOG_URL)
        .header("User-Agent", format!("deew/{}", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| e.to_string())?;
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let encoded = json
        .get("content")
        .and_then(|c| c.as_str())
        .ok_or("no content field")?;
    let compact: String = encoded.split_whitespace().collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(compact)
        .map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

/// Wrap width for a terminal of `term` columns: the terminal width, at most
/// 120 and at least 20 so the hanging indent always leaves room for text.
fn changelog_width(term: usize) -> usize {
    term.clamp(20, 120)
}

pub fn print_changelog() -> ! {
    let content = match fetch_changelog() {
        Ok(content) => content,
        Err(_) => print_exit(ErrorKind::Changelog, None),
    };
    let width = changelog_width(crate::term::console_width());
    for line in changelog_wrapped(&content, width) {
        rprintln!("{}", line);
    }
    std::process::exit(0);
}
