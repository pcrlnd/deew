//! The activity log printed to the terminal of deew-web: logins and encodes,
//! one line per event as `[MM.DD. - HH:MM:SS] message` in local time.

use crate::cmdline;
use chrono::{Datelike, Local, NaiveDateTime, Timelike};
use serde::Deserialize;
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

/// Longest name (in characters) printed for a user or a file.
const MAX_NAME: usize = 200;

fn stamp(time: NaiveDateTime) -> String {
    format!(
        "[{:02}.{:02}. - {:02}:{:02}:{:02}]",
        time.month(),
        time.day(),
        time.hour(),
        time.minute(),
        time.second()
    )
}

/// The line as printed: the time dimmed when `color`, the message plain.
fn render_line(time: NaiveDateTime, message: &str, color: bool) -> String {
    let markup = format!(
        "[dim]{}[/dim] {}",
        cmdline::esc(&stamp(time)),
        cmdline::esc(message)
    );
    cmdline::render(&markup, color)
}

/// Print one line to stdout; never panics and ignores a closed stdout.
pub fn log(message: &str) {
    let line = render_line(
        Local::now().naive_local(),
        message,
        cmdline::color_enabled(),
    );
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Text from a client made safe to print: control characters (escape
/// sequences, line breaks) become `?`, surrounding space is removed and a very
/// long text is cut.
pub fn clean(text: &str) -> String {
    let text: String = text
        .trim()
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    if text.chars().count() > MAX_NAME {
        let cut: String = text.chars().take(MAX_NAME).collect();
        format!("{cut}...")
    } else {
        text
    }
}

/// The last component of a path written with `/` or `\`.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or(path)
}

/// Input files named in the arguments of a run: the values of `-i` /
/// `--input` that are existing files or folders.
fn input_names(args: &[String]) -> Vec<String> {
    args.iter()
        .skip_while(|a| !matches!(a.as_str(), "-i" | "--input"))
        .skip(1)
        .take_while(|a| !a.starts_with('-'))
        .filter(|a| Path::new(a).exists())
        .map(|a| clean(file_name(a)))
        .collect()
}

/// Turns the events and the exit of one deew run into log messages.
pub struct EncodeLog {
    /// The run reports events (`jobs`, `progress`, `done`).
    native: bool,
    files: Vec<String>,
    started: HashSet<usize>,
    done: HashSet<usize>,
    stop_requested: bool,
    /// Inputs named in the arguments (for runs without events).
    inputs: Vec<String>,
}

impl EncodeLog {
    /// For a new run; returns the log with the messages for its start.
    pub fn begin(args: &[String], native: bool) -> (Self, Vec<String>) {
        let inputs = input_names(args);
        let messages = if native {
            Vec::new()
        } else {
            vec![format!("encode started - {}", Self::joined(&inputs))]
        };
        let log = Self {
            native,
            files: Vec::new(),
            started: HashSet::new(),
            done: HashSet::new(),
            stop_requested: false,
            inputs,
        };
        (log, messages)
    }

    fn joined(names: &[String]) -> String {
        if names.is_empty() {
            "deew".to_string()
        } else {
            names.join(", ")
        }
    }

    fn name(&self, job: usize) -> String {
        self.files
            .get(job)
            .cloned()
            .unwrap_or_else(|| format!("job {}", job + 1))
    }

    pub fn stop_requested(&mut self) {
        self.stop_requested = true;
    }

    /// Messages for one event line of the CLI.
    pub fn event(&mut self, line: &str) -> Vec<String> {
        #[derive(Deserialize)]
        struct Event {
            r#type: String,
            #[serde(default)]
            files: Vec<String>,
            job: Option<usize>,
            result: Option<String>,
            error: Option<String>,
        }
        let Ok(event) = serde_json::from_str::<Event>(line) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        match event.r#type.as_str() {
            "jobs" => {
                self.files = event.files.iter().map(|f| clean(file_name(f))).collect();
            }
            "progress" | "done" => {
                let Some(job) = event.job else {
                    return out;
                };
                if self.done.contains(&job) {
                    return out;
                }
                if self.started.insert(job) {
                    out.push(format!("encode started - {}", self.name(job)));
                }
                if event.r#type == "done" {
                    self.done.insert(job);
                    let name = self.name(job);
                    out.push(match event.result.as_deref() {
                        Some("finished") => format!("encode finished - {name}"),
                        Some("stopped") => format!("encode stopped - {name}"),
                        _ => {
                            let reason = clean(event.error.as_deref().unwrap_or("unknown error"));
                            format!("encode failed - {name}: {reason}")
                        }
                    });
                }
            }
            _ => {}
        }
        out
    }

    /// Messages when the process exits with `code`.
    pub fn exit(&mut self, code: Option<i32>) -> Vec<String> {
        let mut out = Vec::new();
        if self.native && !self.files.is_empty() {
            // Jobs the CLI did not report as done (killed or crashed).
            for job in 0..self.files.len() {
                if self.done.contains(&job) {
                    continue;
                }
                // Jobs that never started are not mentioned.
                if self.started.contains(&job) {
                    let name = self.name(job);
                    out.push(self.unfinished(&name, code));
                }
            }
        } else {
            let name = Self::joined(&self.inputs);
            out.push(match code {
                Some(0) => format!("encode finished - {name}"),
                _ if self.stop_requested => format!("encode stopped - {name}"),
                Some(c) => format!("encode failed - {name}: deew exited with code {c}"),
                None => format!("encode failed - {name}: deew was terminated"),
            });
        }
        out
    }

    fn unfinished(&self, name: &str, code: Option<i32>) -> String {
        if self.stop_requested {
            format!("encode stopped - {name}")
        } else if code == Some(0) {
            format!("encode finished - {name}")
        } else {
            let reason = match code {
                Some(c) => format!("deew exited with code {c}"),
                None => "deew was terminated".to_string(),
            };
            format!("encode failed - {name}: {reason}")
        }
    }
}
