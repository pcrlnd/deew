//! Input files: the expansion of folders and the report of the files that
//! can't be encoded.

use crate::error::escape;
use crate::probe::{ProbeError, TrackIndex, track_range};
use std::path::Path;
use unicode_width::UnicodeWidthStr;

/// One input file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    /// What is given to the tools.
    pub path: String,
    /// What lists show: the name in its folder, or the path as given.
    pub name: String,
    /// The folder (as given) the file comes from, `None` for a direct input.
    pub folder: Option<String>,
    /// Known to be unusable without probing it.
    pub bad_name: bool,
}

/// Regular, non-hidden files of a directory (like `glob(dir/*)`), by name.
fn list_directory(dir: &str) -> Vec<Input> {
    let mut names: Vec<std::ffi::OsString> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.file_name())
        .filter(|name| !name.to_string_lossy().starts_with('.'))
        .collect();
    names.sort();
    // the `.atmos.audio` and `.atmos.metadata` of a DAMF belong to its `.atmos`
    let listed: Vec<String> = names
        .iter()
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    names
        .into_iter()
        .filter(|name| !crate::master::is_damf_part(&name.to_string_lossy(), &listed))
        .map(|name| {
            let name_text = name.to_string_lossy().into_owned();
            Input {
                path: format!("{dir}{}{name_text}", std::path::MAIN_SEPARATOR),
                bad_name: name.to_str().is_none(),
                name: name_text,
                folder: Some(dir.to_string()),
            }
        })
        .collect()
}

/// Expands a folder into its files; anything else is one direct input.
pub fn expand(input: &str) -> Vec<Input> {
    if Path::new(input).is_dir() {
        list_directory(input)
    } else {
        vec![Input {
            path: input.to_string(),
            name: input.to_string(),
            folder: None,
            bad_name: false,
        }]
    }
}

/// An input that doesn't exist and has a wildcard (`*` or `?`): no shell
/// expands it on Windows, so deew does.
pub fn is_pattern(input: &str) -> bool {
    input.contains(['*', '?']) && !Path::new(input).exists()
}

/// The pattern for the `glob` crate: only `*`, `?` and `**` are special,
/// the brackets of `[Group]` are literal.
fn glob_pattern(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for c in input.chars() {
        match c {
            '[' => out.push_str("[[]"),
            ']' => out.push_str("[]]"),
            c => out.push(c),
        }
    }
    out
}

/// Expands a pattern into the regular, non-hidden files it matches, sorted.
/// A DAMF's `.atmos.audio` and `.atmos.metadata` are left out like in a
/// folder listing. No match is an error (the message).
pub fn expand_pattern(pattern: &str) -> Result<Vec<Input>, String> {
    let no_match = || format!("no files match '{pattern}'");
    let options = glob::MatchOptions {
        case_sensitive: !cfg!(windows),
        require_literal_separator: true,
        // not `true`: glob panics on a name that isn't UTF-8 then, hidden
        // files and folders are filtered below
        require_literal_leading_dot: false,
    };
    // the folders before the first wildcard are given, not matched
    let fixed = Path::new(pattern)
        .components()
        .take_while(|c| !c.as_os_str().to_string_lossy().contains(['*', '?']))
        .count();
    let paths = glob::glob_with(&glob_pattern(pattern), options).map_err(|_| no_match())?;
    let mut files: Vec<std::path::PathBuf> = paths
        .flatten()
        .filter(|path| path.is_file())
        .filter(|path| {
            path.components()
                .skip(fixed)
                .all(|c| !c.as_os_str().to_string_lossy().starts_with('.'))
        })
        .collect();
    files.sort();
    let mut dir_names: std::collections::HashMap<std::path::PathBuf, Vec<String>> =
        std::collections::HashMap::new();
    let mut list = Vec::new();
    for path in files {
        let Some(name) = path.file_name() else {
            continue;
        };
        let name_text = name.to_string_lossy().into_owned();
        let folder = path.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
        if name_text.to_lowercase().contains(".atmos.") {
            let siblings = dir_names.entry(folder.clone()).or_insert_with(|| {
                let dir = if folder.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    &folder
                };
                std::fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            });
            if crate::master::is_damf_part(&name_text, siblings) {
                continue;
            }
        }
        let folder_text = if folder.as_os_str().is_empty() {
            ".".to_string()
        } else {
            folder.to_string_lossy().into_owned()
        };
        list.push(Input {
            bad_name: name.to_str().is_none(),
            path: path.to_string_lossy().into_owned(),
            name: name_text,
            folder: Some(folder_text),
        });
    }
    if list.is_empty() {
        return Err(no_match());
    }
    Ok(list)
}

/// The path with `.`, `..` and links resolved, to tell if two inputs are
/// the same file.
fn normalized(path: &str) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| std::path::PathBuf::from(path))
}

/// Leaves the first of the inputs that are the same file.
pub fn dedup(list: Vec<Input>) -> Vec<Input> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .filter(|input| seen.insert(normalized(&input.path)))
        .collect()
}

/// A file that can't be encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub name: String,
    pub folder: Option<String>,
    pub error: ProbeError,
}

impl Problem {
    /// A file of a folder that isn't audio: it can be left out.
    pub fn skippable(&self) -> bool {
        self.folder.is_some() && self.error.skippable()
    }
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("{count} {one}")
    } else {
        format!("{count} {many}")
    }
}

/// Indented rows `name  reason` with the reasons aligned.
fn rows(items: &[(String, String)], indent: usize) -> String {
    let width = items.iter().map(|(n, _)| n.width()).max().unwrap_or(0) + 2;
    items
        .iter()
        .map(|(name, reason)| {
            let pad = " ".repeat(width - name.width());
            format!(
                "{}{}{pad}{}",
                " ".repeat(indent),
                escape(name),
                escape(reason)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Where the file is: the folder as given joined with the name (no doubled
/// separator), or the path as given for a direct input.
fn located_name(p: &Problem) -> String {
    match &p.folder {
        Some(folder) => format!(
            "{}{}{}",
            folder.trim_end_matches(['/', '\\']),
            std::path::MAIN_SEPARATOR,
            p.name
        ),
        None => p.name.clone(),
    }
}

fn problem_rows(problems: &[&Problem], indent: usize) -> String {
    let items: Vec<(String, String)> = problems
        .iter()
        .map(|p| (p.name.clone(), p.error.message()))
        .collect();
    rows(&items, indent)
}

/// The text after `ERROR: ` for these (non-skippable) errors.
pub fn errors_text(errors: &[&Problem], track_index: TrackIndex) -> String {
    if let [only] = errors {
        let name = format!("[bold yellow]{}[/bold yellow]", escape(&located_name(only)));
        return match &only.error {
            ProbeError::NoAudio => format!("{name} has no audio track."),
            ProbeError::MissingTrack { index, count } => format!(
                "{name} has no audio track {index} (-ti), it has {}.",
                track_range(*count)
            ),
            ProbeError::Unreadable => format!("{name}: {}.", only.error.message()),
            other => format!("{name}: {}", escape(&other.message())),
        };
    }
    let count = errors.len();
    let all_missing = errors
        .iter()
        .all(|p| matches!(p.error, ProbeError::MissingTrack { .. }));
    if all_missing {
        let items: Vec<(String, String)> = errors
            .iter()
            .map(|p| match p.error {
                ProbeError::MissingTrack { count, .. } => (
                    located_name(p),
                    format!(
                        "{} {}",
                        plural(count, "audio track", "audio tracks"),
                        track_range(count).split_once(' ').map_or("", |(_, r)| r)
                    ),
                ),
                _ => unreachable!(),
            })
            .collect();
        return format!(
            "{count} files have no audio track {} (-ti {track_index}):\n{}",
            track_index.n,
            rows(&items, 2)
        );
    }
    format!("{count} files can't be encoded:\n{}", located_rows(errors))
}

fn located_rows(errors: &[&Problem]) -> String {
    let items: Vec<(String, String)> = errors
        .iter()
        .map(|p| (located_name(p), p.error.message()))
        .collect();
    rows(&items, 2)
}

/// The folders of the problems, in order of appearance.
fn folders<'a>(problems: &[&'a Problem]) -> Vec<&'a str> {
    let mut list: Vec<&str> = Vec::new();
    for folder in problems.iter().filter_map(|p| p.folder.as_deref()) {
        if !list.contains(&folder) {
            list.push(folder);
        }
    }
    list
}

/// One block per folder listing the skipped files.
pub fn skip_blocks(skipped: &[&Problem]) -> Vec<String> {
    folders(skipped)
        .into_iter()
        .map(|folder| {
            let here: Vec<&Problem> = skipped
                .iter()
                .copied()
                .filter(|p| p.folder.as_deref() == Some(folder))
                .collect();
            let count = plural(here.len(), "file", "files");
            format!(
                "[bold yellow]{count}[/bold yellow] in {} can't be encoded:\n{}",
                escape(folder),
                problem_rows(&here, 2)
            )
        })
        .collect()
}

/// The text after `ERROR: ` when no file is left.
pub fn none_left_text(skipped: &[&Problem]) -> String {
    let list = folders(skipped);
    if let [folder] = list.as_slice() {
        return format!(
            "no file in [bold yellow]{}[/bold yellow] can be encoded:\n{}",
            escape(folder),
            problem_rows(skipped, 2)
        );
    }
    let groups: Vec<String> = list
        .into_iter()
        .map(|folder| {
            let here: Vec<&Problem> = skipped
                .iter()
                .copied()
                .filter(|p| p.folder.as_deref() == Some(folder))
                .collect();
            format!("  {}\n{}", escape(folder), problem_rows(&here, 4))
        })
        .collect();
    format!("no input file can be encoded:\n{}", groups.join("\n"))
}

/// What is asked before leaving the files out, and what is said with `-np`.
pub fn skip_question(skipped: usize, remaining: usize) -> (String, String) {
    let them = if skipped == 1 { "it" } else { "them" };
    let rest = if remaining == 1 {
        "the other file".to_string()
    } else {
        format!("the other {remaining} files")
    };
    (
        format!("Skip {them} and encode {rest}?"),
        format!("Skipping {them}, encoding {rest}."),
    )
}
