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

/// The plain line for `message` at `time`.
pub fn log_line(time: NaiveDateTime, message: &str) -> String {
    format!("{} {message}", stamp(time))
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn time(month: u32, day: u32, h: u32, m: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, month, day)
            .unwrap()
            .and_hms_opt(h, m, s)
            .unwrap()
    }

    #[test]
    fn line_format() {
        assert_eq!(
            log_line(time(11, 30, 16, 54, 20), "user logged in"),
            "[11.30. - 16:54:20] user logged in"
        );
    }

    #[test]
    fn line_is_zero_padded() {
        assert_eq!(log_line(time(1, 2, 3, 4, 5), "x"), "[01.02. - 03:04:05] x");
        assert_eq!(
            log_line(time(12, 31, 0, 0, 0), "x"),
            "[12.31. - 00:00:00] x"
        );
    }

    #[test]
    fn render_dims_only_the_stamp() {
        let t = time(11, 30, 16, 54, 20);
        assert_eq!(
            render_line(t, "a [b] c", false),
            "[11.30. - 16:54:20] a [b] c"
        );
        assert_eq!(
            render_line(t, "a", true),
            "\x1b[0m\x1b[2m[11.30. - 16:54:20]\x1b[0m a\x1b[0m"
        );
    }

    #[test]
    fn clean_removes_control_characters() {
        assert_eq!(clean("  bob\x1b[31m\n "), "bob?[31m");
        assert_eq!(clean(&"a".repeat(300)).chars().count(), MAX_NAME + 3);
    }

    #[test]
    fn file_names_from_paths() {
        assert_eq!(file_name("/a/b/c.mkv"), "c.mkv");
        assert_eq!(file_name(r"C:\a\b.mkv"), "b.mkv");
        assert_eq!(file_name("c.mkv"), "c.mkv");
    }

    fn feed(log: &mut EncodeLog, lines: &[&str]) -> Vec<String> {
        lines.iter().flat_map(|l| log.event(l)).collect()
    }

    #[test]
    fn native_events_give_one_line_per_file() {
        let (mut log, start) = EncodeLog::begin(&[], true);
        assert!(start.is_empty());
        let out = feed(
            &mut log,
            &[
                r#"{"type":"hello","version":"5"}"#,
                r#"{"type":"jobs","files":["/in/a.mkv","/in/b.mkv"]}"#,
                r#"{"type":"progress","job":0,"stage":"starting"}"#,
                r#"{"type":"progress","job":0,"stage":"encode","percent":5}"#,
                r#"{"type":"done","job":0,"result":"finished","took":3}"#,
                r#"{"type":"done","job":1,"result":"failed","error":"bad\nthing","took":1}"#,
            ],
        );
        assert_eq!(
            out,
            [
                "encode started - a.mkv",
                "encode finished - a.mkv",
                "encode started - b.mkv",
                "encode failed - b.mkv: bad?thing",
            ]
        );
        assert!(log.exit(Some(1)).is_empty());
    }

    #[test]
    fn native_stopped_and_killed_jobs() {
        let (mut log, _) = EncodeLog::begin(&[], true);
        feed(
            &mut log,
            &[
                r#"{"type":"jobs","files":["a.mkv","b.mkv"]}"#,
                r#"{"type":"progress","job":0,"stage":"encode"}"#,
                r#"{"type":"done","job":0,"result":"stopped","took":1}"#,
            ],
        );
        log.stop_requested();
        // job 1 never started: nothing is claimed about it when stopped
        assert!(log.exit(None).is_empty());
    }

    #[test]
    fn native_crash_reports_started_unfinished_jobs() {
        let (mut log, _) = EncodeLog::begin(&[], true);
        feed(
            &mut log,
            &[
                r#"{"type":"jobs","files":["a.mkv"]}"#,
                r#"{"type":"progress","job":0,"stage":"encode"}"#,
            ],
        );
        assert_eq!(
            log.exit(Some(2)),
            ["encode failed - a.mkv: deew exited with code 2"]
        );
    }

    #[test]
    fn plain_run_logs_one_job() {
        let args = vec!["-i".to_string(), "/nonexistent".to_string()];
        let (mut log, start) = EncodeLog::begin(&args, false);
        assert_eq!(start, ["encode started - deew"]);
        assert_eq!(log.exit(Some(0)), ["encode finished - deew"]);
        log.stop_requested();
        assert_eq!(log.exit(Some(1)), ["encode stopped - deew"]);
    }
}
