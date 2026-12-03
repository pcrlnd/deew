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
    let agent: ureq::Agent = ureq::Agent::config_builder()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup;

    #[test]
    fn latest_deew_prefers_versions_json() {
        let rel = serde_json::json!({"tag_name": "5.7.3"});
        let vj = r#"{"deew": "5.7.2", "deew-gui": "1.1.4"}"#;
        assert_eq!(latest_deew(&rel, Some(vj)).as_deref(), Some("5.7.2"));
        assert_eq!(latest_deew(&rel, None).as_deref(), Some("5.7.3"));
        assert_eq!(latest_deew(&rel, Some("garbage")).as_deref(), Some("5.7.3"));
        let no_key = r#"{"deew-gui": "1.1.4"}"#;
        assert_eq!(latest_deew(&rel, Some(no_key)).as_deref(), Some("5.7.3"));
        let v_tag = serde_json::json!({"tag_name": "v5.7.3"});
        assert_eq!(latest_deew(&v_tag, None).as_deref(), Some("5.7.3"));
        assert_eq!(latest_deew(&serde_json::json!({}), None), None);
    }

    #[test]
    #[ignore = "network"]
    fn live_fetch_latest_prints() {
        println!("fetch_latest = {:?}", fetch_latest());
    }

    fn sections(all: bool) -> SummarySections {
        if all {
            SummarySections::all()
        } else {
            SummarySections::default()
        }
    }

    fn data(sections: &SummarySections) -> SummaryData<'_> {
        SummaryData {
            sections,
            latest: "[red]couldn't fetch".into(),
            versions: Versions {
                dee: Version::Found("6.7.0".into()),
                truehdd: Version::Found("0.6.2".into()),
                harletty: Version::NotFound,
                shim: Version::NotFound,
                ffmpeg: Version::Found("7.1.5".into()),
                ffprobe: Version::CouldntParse,
            },
            channels: 6,
            master_source: None,
            dtsx: false,
            auro: None,
            mode: None,
            sample_rates: &[48000],
            bit_depths: &[24, 24],
            measure_only: false,
            format: Format::Ddp,
            output_channels: "5.1".to_string(),
            profile: None,
            bitrate: Some(1024),
            dialnorm: 0,
            output_dir: "/out/di[r]",
            files: 2,
            output_names: &[],
            instances: 2.5,
            piping: None,
            truehdd: None,
            harletty: None,
            delay: "0ms".into(),
            temp_path: "/tmp/de[ew",
        }
    }

    /// Tables rendered by `rich` (from the Python implementation) for
    /// several settings and console widths.
    #[test]
    fn tables_match_rich() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/summary_cases.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let p = &case["params"];
            let s = |key: &str| p[key].as_str().unwrap();
            let sections = SummarySections {
                order: SummarySections::all()
                    .order
                    .into_iter()
                    .filter(|s| p["sections"][s.name()].as_bool().unwrap())
                    .collect(),
            };
            let bit_depths: Vec<u32> = p["bit_depths"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d.as_u64().unwrap() as u32)
                .collect();
            let version = |key: &str| {
                if s(key) == COULDNT_PARSE {
                    Version::CouldntParse
                } else {
                    Version::Found(s(key).to_string())
                }
            };
            let data = SummaryData {
                sections: &sections,
                latest: s("latest").to_string(),
                versions: Versions {
                    dee: version("dee"),
                    ffmpeg: version("ffmpeg"),
                    ffprobe: version("ffprobe"),
                    ..Versions::default()
                },
                channels: p["channels"].as_i64().unwrap(),
                master_source: None,
                dtsx: false,
                auro: None,
                mode: None,
                sample_rates: &[48000],
                bit_depths: &bit_depths,
                measure_only: p["measure_only"].as_bool().unwrap(),
                format: Format::parse(s("format")).unwrap(),
                output_channels: channel_name(p["outchannels"].as_i64().unwrap()).to_string(),
                profile: None,
                bitrate: p["bitrate"].as_u64().map(|b| b as u32),
                dialnorm: p["dialnorm"].as_i64().unwrap(),
                output_dir: s("output"),
                files: p["files"].as_u64().unwrap() as usize,
                output_names: &[],
                instances: p["instances"].as_f64().unwrap(),
                piping: None,
                truehdd: None,
                harletty: None,
                delay: s("delay_text").to_string(),
                temp_path: s("temp"),
            };
            let width = case["width"].as_u64().unwrap() as usize;
            let mut rows = summary_rows(&data);
            // The fixtures are older than the truehdd and dee_shim rows and the
            // AC4 channels, only the renderer is compared.
            rows.retain(|r| !r.cells[0].contains("truehdd") && !r.cells[0].contains("dee_shim"));
            // ... and older than the Sample rate row and the Files row in the
            // Input(s) section
            rows.retain(|r| r.cells[0] != "Sample rate");
            if let Some(files) = rows.iter().position(|r| r.cells[0] == "Files") {
                rows.remove(files);
                rows[files - 1].end_section = true;
            }
            if sections.has(SummarySection::Other) {
                let other = rows
                    .iter()
                    .position(|r| r.cells[0].contains("Other"))
                    .unwrap();
                let count = data.files.to_string();
                rows.insert(other + 1, row(&["Files", &count], false));
            }
            for r in &mut rows {
                // rich crops instead of folding the temp path (see `folds_temp_path`)
                r.fold = false;
                if data.format == Format::Ac4 && r.cells == ["Channels", "stereo"] {
                    r.cells[1] = "immersive stereo".to_string();
                }
            }
            let text = strip(&render_table("Encoding summary", &rows, width));
            let expected = case["expected"].as_str().unwrap().trim_end_matches('\n');
            // the fixtures show the version they were made with
            let expected = expected.replace("3.6.5", env!("CARGO_PKG_VERSION"));
            assert_eq!(text, expected, "width {width}: {p}");
        }
    }

    #[test]
    fn delay_values() {
        for (arg, want) in [
            ("-5.1ms", "-5.1ms"),
            ("+1,52s", "1520ms"),
            ("-24@pal", "-960ms"),
            ("+10@24000/1001", "417.083ms"),
            ("+0ms", "0ms"),
            ("-0ms", "0ms"),
            ("-0.0004ms", "0ms"),
            ("+100ms", "100ms"),
            ("+5s", "5000ms"),
        ] {
            assert_eq!(delay_summary(Some(arg), &[]).as_deref(), Ok(want), "{arg}");
        }
        assert_eq!(delay_summary(Some("10ms"), &[]), Err(()));
        assert_eq!(delay_summary(Some("+10"), &["a.mkv".into()]), Err(()));
    }

    #[test]
    fn delay_from_filenames() {
        let f = |names: &[&str]| {
            let files: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            delay_summary(None, &files).unwrap()
        };
        assert_eq!(f(&["a.mkv", "b.mkv"]), "0ms");
        assert_eq!(f(&["a.mkv"]), "0ms");
        assert_eq!(f(&["x/a DELAY -24ms.mka"]), "-24ms (parsed from filenames)");
        assert_eq!(
            f(&[
                "a DELAY -24ms.mka",
                "b DELAY -24ms.mka",
                "c DELAY -24ms.mka"
            ]),
            "-24ms (parsed from filenames)"
        );
        assert_eq!(f(&["a DELAY 1s.mka"]), "1000ms (parsed from filenames)");
        // same value written differently
        assert_eq!(
            f(&["a DELAY 1000ms.mka", "b DELAY +1s.mka"]),
            "1000ms (parsed from filenames)"
        );
        assert_eq!(
            f(&["a DELAY -24ms.mka", "b DELAY +24ms.mka"]),
            "mixed (parsed from filenames)"
        );
        // untagged files count as 0ms
        assert_eq!(
            f(&["a DELAY -24ms.mka", "b.mka"]),
            "mixed (parsed from filenames)"
        );
        assert_eq!(
            f(&["a DELAY +0ms.mka", "b.mka"]),
            "0ms (parsed from filenames)"
        );
        // the -d value wins over the names
        assert_eq!(
            delay_summary(Some("-5.1ms"), &["a DELAY -24ms.mka".into()]).unwrap(),
            "-5.1ms"
        );
        assert_eq!(delay_summary(Some(""), &["a.mka".into()]).unwrap(), "0ms");
    }

    #[test]
    fn bit_depth_cell_values() {
        assert_eq!(bit_depth_cell(&[24]), "24");
        assert_eq!(bit_depth_cell(&[16, 16, 16]), "16");
        assert_eq!(bit_depth_cell(&[16, 24]), "16/24");
        assert_eq!(bit_depth_cell(&[24, 24, 32]), "24/32");
        assert_eq!(bit_depth_cell(&[32, 16, 24, 16]), "16/24/32");
    }

    #[test]
    fn sample_rate_cell_values() {
        assert_eq!(sample_rate_cell(&[48000]), "48 kHz");
        assert_eq!(sample_rate_cell(&[44100, 44100]), "44.1 kHz");
        assert_eq!(sample_rate_cell(&[22050]), "22.05 kHz");
        assert_eq!(sample_rate_cell(&[88200]), "88.2 kHz");
        assert_eq!(sample_rate_cell(&[176400]), "176.4 kHz");
        assert_eq!(sample_rate_cell(&[48000, 44100, 48000]), "44.1/48 kHz");
    }

    #[test]
    fn sections_follow_the_list_order() {
        let sections = SummarySections {
            order: vec![
                SummarySection::Other,
                SummarySection::InputInfo,
                SummarySection::DeewInfo,
            ],
        };
        let rows = summary_rows(&data(&sections));
        let at = |label: &str| {
            rows.iter()
                .position(|r| r.cells[0].contains(label))
                .unwrap()
        };
        assert!(at("Other") < at("Input") && at("Input") < at("Version"));
        assert!(!rows.iter().any(|r| r.cells[0].contains("Output")));
        // a separator after each section but the last, none doubled
        let seps = rows.iter().filter(|r| r.end_section).count();
        assert_eq!(seps, 3); // the last one is not drawn
        assert!(rows[at("Input") - 1].end_section);
        assert!(rows[at("Version") - 1].end_section);
        let text = strip(&render_table("Encoding summary", &rows, 100));
        assert_eq!(text.matches('├').count(), 2, "{text}");
        assert!(text.find("Max instances").unwrap() < text.find("Version").unwrap());
    }

    #[test]
    fn measure_only_output_section_leaves_no_separator() {
        let sections = SummarySections {
            order: vec![
                SummarySection::InputInfo,
                SummarySection::OutputInfo,
                SummarySection::Other,
            ],
        };
        let mut d = data(&sections);
        d.measure_only = true;
        let rows = summary_rows(&d);
        assert_eq!(rows.iter().filter(|r| r.end_section).count(), 1);
    }

    #[test]
    fn input_section_rows() {
        let sections = sections(true);
        let rows = summary_rows(&data(&sections));
        let label = |i: usize| rows[i].cells[0].as_str();
        let at = rows
            .iter()
            .position(|r| r.cells[0].contains("Input"))
            .unwrap();
        let input: Vec<&str> = (at + 1..at + 5).map(label).collect();
        assert_eq!(input, ["Channels", "Sample rate", "Bit depth", "Files"]);
        assert!(rows[at + 4].end_section && !rows[at + 3].end_section);
        let other = rows
            .iter()
            .position(|r| r.cells[0].contains("Other"))
            .unwrap();
        assert_eq!(label(other + 1), "Max instances");
        assert!(rows.iter().filter(|r| r.cells[0] == "Files").count() == 1);
    }

    /// Characters of `ansi` that are rendered while an SGR style is active.
    fn styled_chars(ansi: &str, targets: &str) -> Vec<(usize, char)> {
        let mut bad = Vec::new();
        let mut last_sgr: Option<String> = None;
        let mut chars = ansi.chars().enumerate().peekable();
        while let Some((i, ch)) = chars.next() {
            if ch == '\x1b' {
                let mut seq = String::from(ch);
                for (_, c) in chars.by_ref() {
                    seq.push(c);
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
                if seq.ends_with('m') {
                    // Reset followed by re-applied styles shows up as the
                    // last sequence not being a plain reset.
                    last_sgr = Some(seq);
                }
            } else if targets.contains(ch) && last_sgr.as_deref().is_some_and(|s| s != "\x1b[0m") {
                bad.push((i, ch));
            }
        }
        bad
    }

    #[test]
    fn borders_are_never_styled() {
        let s = sections(true);
        let mut d = data(&s);
        d.versions.ffprobe = Version::Found("7.1.5".into());
        let mut rows = summary_rows(&d);
        rows.push(row(&["[bold cyan]Version", "[cyan]DEE version"], true));
        rows.push(row(&["[bold yellow]Input", "[red]couldn't fetch"], false));
        let table = render_table("[bold]Encoding summary", &rows, 80);
        let ansi = markup::render(&table, true);
        assert!(ansi.contains("\x1b[1;36m"), "colors expected");
        let borders = "│├┼┤└┴┘┌┬┐─";
        let bad = styled_chars(&ansi, borders);
        assert!(bad.is_empty(), "styled border chars: {bad:?}\n{ansi}");
        // The helper does detect leaks.
        let leaky = markup::render("[bold cyan]a│b", true);
        assert!(!styled_chars(&leaky, borders).is_empty());
        println!("{}", ansi.replace('\x1b', "^["));
    }

    #[test]
    fn sections_and_output_variants() {
        let mut s = sections(false);
        s.order.push(SummarySection::OutputInfo);
        let mut d = data(&s);
        d.format = Format::Thd;
        d.bitrate = None;
        d.dialnorm = -27;
        let rows = summary_rows(&d);
        let texts: Vec<Vec<String>> = rows.iter().map(|r| r.cells.clone()).collect();
        assert_eq!(texts[1], ["Format", "TrueHD"]);
        assert_eq!(texts[3], ["Bitrate", "N/A"]);
        assert_eq!(texts[4], ["Dialnorm", "-27 dB"]);
        assert_eq!(texts[5], ["Directory", "/out/di\\[r]"]);
        assert!(!rows[4].end_section && rows[5].end_section);
        d.format = Format::Ac4;
        d.output_channels = "stereo".to_string();
        d.bitrate = Some(320);
        let rows = summary_rows(&d);
        assert_eq!(rows[2].cells, ["Channels", "stereo"]);
        assert_eq!(rows[3].cells, ["Bitrate", "320 kbps"]);
        d.format = Format::DdpAtmos;
        d.output_channels = "Atmos".to_string();
        d.bitrate = Some(768);
        let rows = summary_rows(&d);
        assert_eq!(rows[1].cells, ["Format", "DDP Atmos"]);
        assert_eq!(rows[2].cells, ["Channels", "Atmos"]);
        assert_eq!(rows[3].cells, ["Bitrate", "768 kbps"]);
        d.format = Format::Aac;
        d.output_channels = "stereo".to_string();
        assert_eq!(summary_rows(&d)[1].cells, ["Format", "AAC"]);
        d.format = Format::Ac4;
        d.measure_only = false;
        d.measure_only = true;
        assert!(summary_rows(&d).is_empty());
        assert!(!any_section(&sections(false)));
        assert!(any_section(&s));
    }

    #[test]
    fn binaries_section_order() {
        let mut s = sections(false);
        s.order.push(SummarySection::Binaries);
        let mut d = data(&s);
        d.versions.shim = Version::Found("0.1.0".into());
        d.versions.ffprobe = Version::CouldntParse;
        let rows = summary_rows(&d);
        let cells: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r.cells[0].as_str(), r.cells[1].as_str()))
            .collect();
        assert_eq!(
            cells,
            [
                ("[cyan]DEE version", "6.7.0"),
                ("[cyan]truehdd version", "0.6.2"),
                ("[cyan]dee_shim version", "0.1.0"),
                ("[cyan]ffmpeg version", "7.1.5"),
                ("[cyan]ffprobe version", "[red]couldn't parse"),
            ]
        );
        assert!(rows[4].end_section && !rows[3].end_section);
        d.versions.truehdd = Version::NotFound;
        d.versions.shim = Version::NotFound;
        let rows = summary_rows(&d);
        assert_eq!(rows[1].cells[1], "[red]not found");
        assert_eq!(rows[2].cells[1], "[red]not found");
        // harletty is optional: a row once it exists
        d.versions.harletty = Version::Found("0.9.0".into());
        let rows = summary_rows(&d);
        let labels: Vec<&str> = rows.iter().map(|r| r.cells[0].as_str()).collect();
        assert_eq!(
            labels,
            [
                "[cyan]DEE version",
                "[cyan]truehdd version",
                "[cyan]harletty version",
                "[cyan]dee_shim version",
                "[cyan]ffmpeg version",
                "[cyan]ffprobe version"
            ]
        );
        assert_eq!(rows[2].cells[1], "0.9.0");
        assert!(rows[5].end_section && !rows[4].end_section);
    }

    #[test]
    fn dtsx_input_is_shown_with_its_bed() {
        let mut s = sections(false);
        s.order.push(SummarySection::InputInfo);
        let mut d = data(&s);
        d.channels = 8;
        d.dtsx = true;
        assert_eq!(summary_rows(&d)[1].cells, ["Channels", "DTS:X 7.1"]);
    }

    #[test]
    fn auro_input_is_shown_with_layout_and_carrier() {
        let mut s = sections(false);
        s.order.push(SummarySection::InputInfo);
        let mut d = data(&s);
        d.channels = 8;
        d.auro = Some((Some("13.1".into()), Some("7.1".into())));
        assert_eq!(
            summary_rows(&d)[1].cells,
            ["Channels", "Auro-3D 13.1 (carried in 7.1)"]
        );
        d.auro = Some((None, Some("7.1".into())));
        assert_eq!(
            summary_rows(&d)[1].cells,
            ["Channels", "Auro-3D (carried in 7.1)"]
        );
    }

    #[test]
    fn odd_input_channels_do_not_panic() {
        let mut s = sections(false);
        s.order.push(SummarySection::InputInfo);
        let mut d = data(&s);
        d.channels = 3;
        assert_eq!(summary_rows(&d)[1].cells, ["Channels", "3 channels"]);
    }

    #[test]
    fn latest_cell() {
        assert_eq!(latest_markup("3.2.2", Ok("3.2.2".into())), "3.2.2");
        assert_eq!(latest_markup("3.2.2", Ok("3.1.0".into())), "3.1.0");
        assert_eq!(
            latest_markup("3.2.2", Ok("3.3.0".into())),
            "[bold green]3.3.0[/bold green] !!!"
        );
        assert_eq!(
            latest_markup("3.2.2", Err("x".into())),
            "[red]couldn't fetch"
        );
    }

    #[test]
    fn narrow_console_wraps_and_truncates() {
        let rows = vec![row(
            &[
                "Temp path",
                &escape("/mnt/x/code/deew4 a b/target/e2e/temp"),
            ],
            false,
        )];
        let text = strip(&render_table("T", &rows, 40));
        assert!(text.lines().all(|l| l.width() <= 40), "{text}");
        assert!(text.contains("/mnt/x/code/deew4 a"), "{text}");
        assert!(text.contains("b/target/e2e/temp"), "{text}");
        let rows = vec![row(
            &[
                "Temp path",
                "/mnt/x/code/deew4/target/e2e/temp/some/long/path",
            ],
            false,
        )];
        let text = strip(&render_table("T", &rows, 40));
        assert!(text.contains("…"), "{text}");
    }

    #[test]
    fn long_directory_keeps_layout() {
        let mut s = sections(false);
        s.order.push(SummarySection::OutputInfo);
        s.order.push(SummarySection::Other);
        let mut d = data(&s);
        let long = "/mnt/x/some very/long output directory/with many/nested/components/and/more";
        d.output_dir = long;
        let rows = summary_rows(&d);
        for width in [80, 46, 34, 25] {
            let text = strip(&render_table("Encoding summary", &rows, width));
            let lines: Vec<&str> = text.lines().skip(1).collect();
            assert!(lines.iter().any(|l| l.contains("Directory")), "{text}");
            let w = lines[0].width();
            assert!(w <= width, "{text}");
            for l in &lines {
                assert_eq!(l.width(), w, "width {width}:\n{text}");
            }
            // borders line up with the top rule
            let junction = |l: &str| -> Vec<usize> {
                l.chars()
                    .enumerate()
                    .filter(|(_, c)| "┌┬┐├┼┤└┴┘│".contains(*c))
                    .map(|(i, _)| i)
                    .collect()
            };
            let top = junction(lines[0]);
            assert_eq!(top.len(), 3);
            for l in &lines {
                let j = junction(l);
                assert!(j.len() == 3 || j.len() == 2, "{text}");
                assert!(j.iter().all(|i| top.contains(i)), "{text}");
            }
        }
    }

    #[test]
    fn fold_behaviour() {
        assert_eq!(fold_lines("abcdefgh", 4, 2), ["abcd", "efgh"]);
        assert_eq!(fold_lines("abcdefghi", 4, 2), ["abcd", "e..."]);
        assert_eq!(fold_lines("abc", 4, 2), ["abc"]);
        assert_eq!(fold_lines("日本語で", 4, 2), ["日本", "語で"]);
        assert_eq!(fold_lines("日本語ですか", 5, 2), ["日本", "語..."]);
    }

    #[test]
    fn folds_temp_path() {
        let s = sections(true);
        let mut d = data(&s);
        let temp = format!("X:\\deew_temp_{}", "a".repeat(58));
        d.temp_path = &temp;
        d.files = 4;
        d.instances = 4.0;
        let rows = summary_rows(&d);
        let text = strip(&render_table("Encoding summary", &rows, MAX_WIDTH));
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[1..].iter().all(|l| l.width() == MAX_WIDTH), "{text}");
        assert_eq!(
            lines[lines.len() - 3..],
            [
                format!("│ Temp path        │ X:\\deew_temp_{} │", "a".repeat(24)),
                format!("│                  │ {}    │", "a".repeat(34)),
                format!("└{}┴{}┘", "─".repeat(18), "─".repeat(39)),
            ]
        );

        // longer than two lines: the second one ends in "..."
        let temp = format!("X:\\deew_temp_{}", "a".repeat(100));
        d.temp_path = &temp;
        let rows = summary_rows(&d);
        let text = strip(&render_table("Encoding summary", &rows, MAX_WIDTH));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[lines.len() - 2],
            format!("│                  │ {}... │", "a".repeat(34))
        );
        // other rows still crop to one line
        let d = SummaryData {
            temp_path: "temp",
            output_dir: &temp,
            ..d
        };
        let text = strip(&render_table(
            "Encoding summary",
            &summary_rows(&d),
            MAX_WIDTH,
        ));
        assert_eq!(
            text.lines().filter(|l| l.contains("aaa")).count(),
            1,
            "{text}"
        );
    }

    #[test]
    fn piping_row_follows_max_instances() {
        let all = sections(true);
        let mut d = data(&all);
        let label = |rows: &[Row], i: usize| rows[i].cells[0].clone();
        let rows = summary_rows(&d);
        let other = rows
            .iter()
            .position(|r| r.cells[0].contains("Other"))
            .unwrap();
        assert_eq!(label(&rows, other + 2), "Delay");
        d.piping = Some("on (auto)".into());
        let rows = summary_rows(&d);
        assert_eq!(label(&rows, other + 2), "Piping");
        assert_eq!(rows[other + 2].cells[1], "on (auto)");
    }

    #[test]
    fn truehdd_row_follows_the_options() {
        let all = sections(true);
        let mut d = data(&all);
        let rows = summary_rows(&d);
        assert!(!rows.iter().any(|r| r.cells[0] == "truehdd"));
        d.truehdd = Some("warp mode normal, bed conform on".into());
        let rows = summary_rows(&d);
        let at = rows.iter().position(|r| r.cells[0] == "truehdd").unwrap();
        assert_eq!(rows[at].cells[1], "warp mode normal, bed conform on");
        assert_eq!(rows[at + 1].cells[0], "Delay");
    }

    #[test]
    fn harletty_row_follows_the_decode() {
        let all = sections(true);
        let mut d = data(&all);
        let rows = summary_rows(&d);
        assert!(!rows.iter().any(|r| r.cells[0] == "harletty"));
        d.truehdd = Some("warp mode loro".into());
        d.harletty = Some("warp mode normal, bed conform on".into());
        let rows = summary_rows(&d);
        let at = rows.iter().position(|r| r.cells[0] == "harletty").unwrap();
        assert_eq!(rows[at].cells[1], "warp mode normal, bed conform on");
        assert_eq!(rows[at - 1].cells[0], "truehdd");
        assert_eq!(rows[at + 1].cells[0], "Delay");
    }

    #[test]
    fn wrap_behaviour() {
        assert_eq!(wrap("a b c", 10), ["a b c"]);
        assert_eq!(wrap("aaa bbb ccc", 7), ["aaa bbb", "ccc"]);
        assert_eq!(wrap("abcdefghij", 5), ["abcd…"]);
        assert_eq!(wrap("ab cdefghij kl", 5), ["ab", "cdef…", "kl"]);
    }
}
