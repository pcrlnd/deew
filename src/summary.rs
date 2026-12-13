//! The "Encoding summary" table: content and a rich-compatible renderer.

use crate::config::{SummarySection, SummarySections};
use crate::error::escape;
use crate::markup::{balanced, strip, visible_width};
use crate::plan::{Format, Profile71, channel_name, filename_delay};
use crate::tools::{COULDNT_PARSE, Version, Versions};
use crate::util::{convert_delay_to_ms, format_g, version_lt};
use std::time::Duration;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const RELEASES_URL: &str = "https://api.github.com/repos/pcrlnd/deew/releases/latest";

/// Widest the table gets, whatever the console width.
pub const MAX_WIDTH: usize = 60;

/// One table row: up to two cells (markup) and whether a separator follows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub cells: Vec<String>,
    pub end_section: bool,
    /// Break the value at any character instead of at spaces, over at most
    /// [`FOLD_LINES`] lines (for paths).
    pub fold: bool,
}

fn row(cells: &[&str], end_section: bool) -> Row {
    Row {
        cells: cells.iter().map(|c| c.to_string()).collect(),
        end_section,
        fold: false,
    }
}

/// `Auro-3D 13.1 (carried in 7.1)`, without what is not known.
pub fn auro_text(layout: Option<&str>, carrier: Option<&str>) -> String {
    let mut text = "Auro-3D".to_string();
    if let Some(layout) = layout {
        text.push(' ');
        text.push_str(layout);
    }
    if let Some(carrier) = carrier {
        text.push_str(&format!(" (carried in {carrier})"));
    }
    text
}

/// Everything shown in the table.
#[derive(Debug, Clone)]
pub struct SummaryData<'a> {
    pub sections: &'a SummarySections,
    /// Markup for the "Latest" row (see [`latest_markup`]).
    pub latest: String,
    pub versions: Versions,
    pub channels: i64,
    /// What the inputs are when they all are Atmos masters (`ADM BWF Atmos
    /// master`), shown instead of their channels and bit depth.
    pub master_source: Option<String>,
    /// Every input is DTS:X: its channels (the bed) are shown as `DTS:X 7.1`.
    pub dtsx: bool,
    /// Every input is Auro-3D with this layout and carrier (`13.1`, `7.1`),
    /// shown as `Auro-3D 13.1 (carried in 7.1)`.
    pub auro: Option<(Option<String>, Option<String>)>,
    /// The AC4 IMS mode when it is not the default (`music`).
    pub mode: Option<&'static str>,
    /// Sample rate in Hz of every input.
    pub sample_rates: &'a [i64],
    /// Normalised bit depth of every input.
    pub bit_depths: &'a [u32],
    pub measure_only: bool,
    pub format: Format,
    /// The channels of the output as shown (`5.0`, `7.1`, `Atmos`, ...).
    pub output_channels: String,
    /// The 7.1 DDP profile.
    pub profile: Option<Profile71>,
    pub bitrate: Option<u32>,
    pub dialnorm: i64,
    /// Resolved absolute output directory.
    pub output_dir: &'a str,
    pub files: usize,
    /// The output file names, only when they are not the default ones.
    pub output_names: &'a [String],
    pub instances: f64,
    /// Text of the "Piping" row, `None` leaves the row out.
    pub piping: Option<String>,
    /// Text of the "truehdd" row (its warp mode and bed conformance), `None`
    /// leaves the row out.
    pub truehdd: Option<String>,
    /// Text of the "harletty" row (its warp mode and bed conformance, for a
    /// DTS:X or Auro-3D source), `None` leaves the row out.
    pub harletty: Option<String>,
    /// Text of the "Delay" row, see [`delay_summary`].
    pub delay: String,
    pub temp_path: &'a str,
}

pub fn version_cell(version: &Version) -> String {
    match version {
        Version::Found(version) => escape(version),
        Version::NotFound => NOT_FOUND.to_string(),
        Version::CouldntParse => COULDNT_PARSE.to_string(),
    }
}

const NOT_FOUND: &str = "[red]not found";

/// Channels of the input, as far as ffprobe reports them.
fn input_channels(channels: i64) -> String {
    match channels {
        1 | 2 | 5 | 6 | 7 | 8 => channel_name(channels).to_string(),
        other => format!("{other} channels"),
    }
}

/// The version rows of the binaries section: label and value (markup).
/// harletty is optional, it has a row when it was found.
pub fn binary_cells(v: &Versions) -> Vec<(&'static str, String)> {
    let mut cells = vec![
        ("DEE version", version_cell(&v.dee)),
        ("truehdd version", version_cell(&v.truehdd)),
    ];
    if v.harletty != Version::NotFound {
        cells.push(("harletty version", version_cell(&v.harletty)));
    }
    cells.extend([
        ("dee_shim version", version_cell(&v.shim)),
        ("ffmpeg version", version_cell(&v.ffmpeg)),
        ("ffprobe version", version_cell(&v.ffprobe)),
    ]);
    cells
}

/// The distinct bit depths sorted, e.g. `24` or `16/24/32`.
fn bit_depth_cell(depths: &[u32]) -> String {
    let mut distinct = depths.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    let depths: Vec<String> = distinct.iter().map(u32::to_string).collect();
    depths.join("/")
}

/// The distinct sample rates in kHz, ascending, e.g. `48 kHz` or `44.1/48 kHz`.
fn sample_rate_cell(rates: &[i64]) -> String {
    let mut distinct = rates.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    let khz: Vec<String> = distinct
        .iter()
        .map(|&r| {
            let text = format!("{:.3}", r as f64 / 1000.0);
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        })
        .collect();
    format!("{} kHz", khz.join("/"))
}

/// A delay in milliseconds as shown in the summary: at most 3 decimals
/// without trailing zeros, no `-0`, e.g. `-5.1ms`. `Err` for an unsupported
/// delay.
fn delay_ms_text(delay: &str) -> Result<String, ()> {
    let (print, _, _) = convert_delay_to_ms(delay, 0)?;
    // `print` is "{:.3} ms"
    let number = print.trim_end_matches(" ms");
    let number = if number.contains('.') {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        number
    };
    Ok(if number == "-0" { "0" } else { number }.to_string())
}

/// The "Delay" row: the `-d` value, else what the file names say.
pub fn delay_summary(arg: Option<&str>, files: &[String]) -> Result<String, ()> {
    if let Some(delay) = arg.filter(|d| !d.is_empty()) {
        return delay_ms_text(delay).map(|n| format!("{n}ms"));
    }
    let tags: Vec<Option<String>> = files.iter().map(|f| filename_delay(f)).collect();
    if tags.iter().all(Option::is_none) {
        return Ok("0ms".to_string());
    }
    // files without a tag have no delay
    let delays = tags
        .iter()
        .map(|t| delay_ms_text(t.as_deref().unwrap_or("+0ms")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(if delays.iter().all(|d| *d == delays[0]) {
        format!("{}ms (parsed from filenames)", delays[0])
    } else {
        "mixed (parsed from filenames)".to_string()
    })
}

pub fn summary_rows(d: &SummaryData) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for section in &d.sections.order {
        let start = rows.len();
        match section {
            SummarySection::DeewInfo => {
                rows.push(row(
                    &["[bold cyan]Version", env!("CARGO_PKG_VERSION")],
                    false,
                ));
                rows.push(row(&["[bold cyan]Latest", &d.latest], true));
            }
            SummarySection::Binaries => {
                let cells = binary_cells(&d.versions);
                let last = cells.len() - 1;
                for (i, (label, cell)) in cells.iter().enumerate() {
                    rows.push(row(&[&format!("[cyan]{label}"), cell], i == last));
                }
            }
            SummarySection::InputInfo => {
                rows.push(row(&["[bold yellow]Input(s)"], false));
                match &d.master_source {
                    Some(source) => rows.push(row(&["Source", &escape(source)], false)),
                    None => {
                        let channels = input_channels(d.channels);
                        let channels = if let Some((layout, carrier)) = &d.auro {
                            auro_text(layout.as_deref(), carrier.as_deref())
                        } else if d.dtsx {
                            format!("DTS:X {channels}")
                        } else {
                            channels
                        };
                        rows.push(row(&["Channels", &channels], false));
                    }
                }
                rows.push(row(
                    &["Sample rate", &sample_rate_cell(d.sample_rates)],
                    false,
                ));
                if d.master_source.is_none() {
                    rows.push(row(&["Bit depth", &bit_depth_cell(d.bit_depths)], false));
                }
                rows.push(row(&["Files", &d.files.to_string()], true));
            }
            SummarySection::OutputInfo if !d.measure_only => {
                rows.push(row(&["[bold yellow]Output"], false));
                rows.push(row(&["Format", d.format.summary_name()], false));
                if let Some(mode) = d.mode {
                    rows.push(row(&["Mode", mode], false));
                }
                rows.push(row(&["Channels", &d.output_channels], false));
                if let Some(profile) = d.profile {
                    let text = match profile {
                        Profile71::Standard => "Standard (dee_shim)",
                        Profile71::Bluray => "Blu-ray",
                    };
                    rows.push(row(&["Profile", text], false));
                }
                let bitrate = match (d.format, d.bitrate) {
                    (Format::Thd, _) | (_, None) => "N/A".to_string(),
                    (_, Some(b)) => format!("{b} kbps"),
                };
                rows.push(row(&["Bitrate", &bitrate], false));
                let dialnorm = if d.dialnorm == 0 {
                    "auto (0)".to_string()
                } else {
                    format!("{} dB", d.dialnorm)
                };
                rows.push(row(&["Dialnorm", &dialnorm], false));
                let names = !d.output_names.is_empty();
                rows.push(row(&["Directory", &escape(d.output_dir)], !names));
                for (i, name) in d.output_names.iter().enumerate() {
                    let label = if i == 0 { "File name" } else { "" };
                    rows.push(row(&[label, &escape(name)], i + 1 == d.output_names.len()));
                }
            }
            SummarySection::Other => {
                rows.push(row(&["[bold yellow]Other"], false));
                rows.push(row(&["Max instances", &format_g(d.instances)], false));
                if let Some(piping) = &d.piping {
                    rows.push(row(&["Piping", piping], false));
                }
                if let Some(truehdd) = &d.truehdd {
                    rows.push(row(&["truehdd", truehdd], false));
                }
                if let Some(harletty) = &d.harletty {
                    rows.push(row(&["harletty", harletty], false));
                }
                rows.push(row(&["Delay", &d.delay], false));
                rows.push(Row {
                    fold: true,
                    ..row(&["Temp path", &escape(d.temp_path)], false)
                });
            }
            _ => {}
        }
        // every section ends with a separator; the one after the last row is
        // not drawn, so any order has exactly one between two sections
        if rows.len() > start {
            rows.last_mut().unwrap().end_section = true;
        }
    }
    if d.sections.order.last() == Some(&SummarySection::Other) {
        // nothing follows the last row
        rows.last_mut().unwrap().end_section = false;
    }
    rows
}

pub fn any_section(s: &SummarySections) -> bool {
    !s.order.is_empty()
}

/// The "Latest" cell: highlighted when a newer release exists.
pub fn latest_markup(current: &str, latest: Result<String, String>) -> String {
    match latest {
        Ok(tag) if version_lt(current, &tag) => {
            format!("[bold green]{}[/bold green] !!!", escape(&tag))
        }
        Ok(tag) => escape(&tag),
        Err(_) => "[red]couldn't fetch".to_string(),
    }
}

/// The latest CLI version: `deew` from the release's `versions.json` (text
/// given when it could be fetched), else the release's `tag_name` without a
/// leading `v`.
fn latest_deew(release: &serde_json::Value, versions: Option<&str>) -> Option<String> {
    versions
        .and_then(crate::update::parse_versions)
        .and_then(|v| v.deew)
        .or_else(|| {
            release
                .get("tag_name")
                .and_then(|t| t.as_str())
                .map(str::to_string)
        })
        .map(|v| v.trim_start_matches('v').to_string())
}

/// Latest CLI version of the latest GitHub release (see `latest_deew`).
pub fn fetch_latest() -> Result<String, String> {
    let agent: ureq::Agent = crate::get_tools::agent_config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let user_agent = format!("deew/{}", env!("CARGO_PKG_VERSION"));
    let get = |url: &str| -> Result<String, String> {
        agent
            .get(url)
            .header("User-Agent", &user_agent)
            .call()
            .map_err(|e| e.to_string())?
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())
    };
    let json: serde_json::Value =
        serde_json::from_str(&get(RELEASES_URL)?).map_err(|e| e.to_string())?;
    let versions = json
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|assets| {
            assets
                .iter()
                .find(|a| a.get("name").and_then(|n| n.as_str()) == Some("versions.json"))
        })
        .and_then(|a| a.get("browser_download_url")?.as_str())
        .and_then(|url| get(url).ok());
    latest_deew(&json, versions.as_deref()).ok_or_else(|| "no tag_name".to_string())
}

// ---------------------------------------------------------------------------
// Table renderer (port of the parts of rich.table.Table used by deew)

const PADDING: usize = 2; // one space on both sides of a cell
const COLUMN_STYLES: [&str; 2] = ["green", "color(231)"];

/// `rich.helpers.ratio_reduce`.
fn ratio_reduce(
    total: usize,
    ratios: &[usize],
    maximums: &[usize],
    values: &[usize],
) -> Vec<usize> {
    let ratios: Vec<usize> = ratios
        .iter()
        .zip(maximums)
        .map(|(&r, &m)| if m > 0 { r } else { 0 })
        .collect();
    let mut total_ratio: usize = ratios.iter().sum();
    if total_ratio == 0 {
        return values.to_vec();
    }
    let mut remaining = total;
    let mut result = Vec::new();
    for ((&ratio, &maximum), &value) in ratios.iter().zip(maximums).zip(values) {
        if ratio > 0 && total_ratio > 0 {
            // Python's round() is half-to-even.
            let share = (ratio as f64 * remaining as f64 / total_ratio as f64).round_ties_even();
            let distributed = maximum.min(share as usize);
            result.push(value.saturating_sub(distributed));
            remaining = remaining.saturating_sub(distributed);
            total_ratio -= ratio;
        } else {
            result.push(value);
        }
    }
    result
}

/// `Table._collapse_widths` with every column wrapable.
fn collapse_widths(mut widths: Vec<usize>, max_width: usize) -> Vec<usize> {
    let mut total: usize = widths.iter().sum();
    while total > 0 && total > max_width {
        let excess = total - max_width;
        let max_column = widths.iter().copied().max().unwrap_or(0);
        let second_max = widths
            .iter()
            .copied()
            .filter(|&w| w != max_column)
            .max()
            .unwrap_or(0);
        let difference = max_column - second_max;
        let ratios: Vec<usize> = widths
            .iter()
            .map(|&w| usize::from(w == max_column))
            .collect();
        if difference == 0 {
            break;
        }
        let max_reduce = vec![excess.min(difference); widths.len()];
        widths = ratio_reduce(excess, &ratios, &max_reduce, &widths);
        total = widths.iter().sum();
    }
    widths
}

fn column_widths(rows: &[Row], max_width: usize) -> Vec<usize> {
    let mut widths = vec![0usize; 2];
    for row in rows {
        for (i, cell) in row.cells.iter().enumerate() {
            widths[i] = widths[i].max(visible_width(cell) + PADDING);
        }
    }
    for w in &mut widths {
        *w = (*w).max(1);
    }
    let extra = widths.len() + 1; // borders
    let max_width = max_width.saturating_sub(extra);
    if widths.iter().sum::<usize>() > max_width {
        widths = collapse_widths(widths, max_width);
        let total: usize = widths.iter().sum();
        if total > max_width {
            let ones = vec![1; widths.len()];
            widths = ratio_reduce(total - max_width, &ones, &widths.clone(), &widths);
        }
    }
    widths
}

/// Split `text` into words the way rich does (`\s*\S+\s*`).
fn words(text: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let start = i;
        while i < text.len() && text[i].is_whitespace() {
            i += 1;
        }
        while i < text.len() && !text[i].is_whitespace() {
            i += 1;
        }
        while i < text.len() && text[i].is_whitespace() {
            i += 1;
        }
        out.push((start, i));
    }
    out
}

fn cells_width(s: &[char]) -> usize {
    s.iter().map(|c| c.width().unwrap_or(0)).sum()
}

/// Crop to `width` columns, ending in an ellipsis if something was cut.
fn truncate_ellipsis(line: &str, width: usize) -> String {
    if line.width() <= width {
        return line.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in line.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > width.saturating_sub(1) {
            break;
        }
        out.push(c);
        used += w;
    }
    // A wide character that does not fit is replaced by a space.
    out.push_str(&" ".repeat(width.saturating_sub(1) - used));
    out.push('…');
    out
}

/// Wrap plain text into lines of at most `width` columns (rich's
/// `Text.wrap` with `overflow="ellipsis"`).
fn wrap(text: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut breaks = Vec::new();
    let mut offset = 0;
    for (start, end) in words(&chars) {
        let word = &chars[start..end];
        let trimmed_len = {
            let mut e = word.len();
            while e > 0 && word[e - 1].is_whitespace() {
                e -= 1;
            }
            cells_width(&word[..e])
        };
        if width.saturating_sub(offset) >= trimmed_len {
            offset += cells_width(word);
        } else if trimmed_len > width {
            if start > 0 {
                breaks.push(start);
            }
            offset = cells_width(word);
        } else if offset > 0 && start > 0 {
            breaks.push(start);
            offset = cells_width(word);
        }
    }
    breaks.push(chars.len());
    let mut lines = Vec::new();
    let mut from = 0;
    for b in breaks {
        if b < from {
            continue;
        }
        let line: String = chars[from..b].iter().collect();
        lines.push(truncate_ellipsis(line.trim_end(), width));
        from = b;
    }
    lines
}

/// Lines a folded cell may take.
const FOLD_LINES: usize = 2;

/// The first `width` columns of `line`.
fn crop(line: &str, width: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for c in line.chars() {
        used += c.width().unwrap_or(0);
        if used > width {
            break;
        }
        out.push(c);
    }
    out
}

/// Break plain text into lines of at most `width` columns at any character,
/// `max_lines` at most; the last one ends in `...` if something was cut.
fn fold_lines(text: &str, width: usize, max_lines: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut used = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > width {
            if lines.len() == max_lines {
                let last = lines.pop().unwrap_or_default();
                let dots = &"..."[..width.min(3)];
                lines.push(format!("{}{dots}", crop(&last, width - dots.len())));
                return lines;
            }
            lines.push(String::new());
            used = 0;
        }
        lines.last_mut().unwrap().push(c);
        used += w;
    }
    lines
}

/// Lines of the cell content for column width `width` (markup).
fn cell_lines(cell: &str, width: usize, fold: bool) -> Vec<String> {
    let inner = width.saturating_sub(PADDING);
    if visible_width(cell) <= inner {
        return vec![cell.to_string()];
    }
    let text = strip(cell);
    let lines = if fold {
        fold_lines(&text, inner, FOLD_LINES)
    } else {
        wrap(&text, inner)
    };
    lines.iter().map(|l| escape(l)).collect()
}

/// Render the table as markup, `console_width` columns at most.
pub fn render_table(title: &str, rows: &[Row], console_width: usize) -> String {
    let widths = column_widths(rows, console_width);
    let table_width = widths.iter().sum::<usize>() + widths.len() + 1;

    let rule = |left: &str, mid: &str, right: &str| {
        let bars: Vec<String> = widths.iter().map(|&w| "─".repeat(w)).collect();
        format!("{left}{}{right}", bars.join(mid))
    };
    let mut out = Vec::new();

    let left = table_width.saturating_sub(title.width()) / 2;
    out.push(format!(
        "{}[not italic bold magenta]{}[/not italic bold magenta]{}",
        " ".repeat(left),
        balanced(title),
        " ".repeat(table_width.saturating_sub(title.width() + left))
    ));
    out.push(rule("┌", "┬", "┐"));
    for (i, row) in rows.iter().enumerate() {
        let cells: Vec<Vec<String>> = (0..widths.len())
            .map(|c| match row.cells.get(c) {
                // only the value column folds
                Some(cell) => cell_lines(cell, widths[c], row.fold && c == 1),
                None => vec![String::new()],
            })
            .collect();
        let height = cells.iter().map(Vec::len).max().unwrap_or(1);
        for line in 0..height {
            let mut text = String::from("│");
            for (c, lines) in cells.iter().enumerate() {
                let content = lines.get(line).map_or("", String::as_str);
                let fill = widths[c].saturating_sub(PADDING + visible_width(content));
                let style = COLUMN_STYLES[c];
                // Cells may carry unclosed tags; rich scopes styles per cell.
                text.push_str(&format!(
                    "[{style}] {}{} [/{style}]│",
                    balanced(content),
                    " ".repeat(fill)
                ));
            }
            out.push(text);
        }
        if row.end_section && i + 1 < rows.len() {
            out.push(rule("├", "┼", "┤"));
        }
    }
    out.push(rule("└", "┴", "┘"));
    out.join("\n")
}
