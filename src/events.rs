//! Structured events for deew-gui and deew-web: when `DEEW_EVENTS_FILE` is
//! set, one compact JSON object per line is appended to that file.

use crate::util::{Gating, Level};
use serde::Serialize;
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

static SINK: OnceLock<Option<Mutex<File>>> = OnceLock::new();

/// What a job is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Starting,
    Ffmpeg,
    Decode,
    Measure,
    Encode,
}

/// Open the file named by `DEEW_EVENTS_FILE` (if any) and write `hello`.
pub fn init() {
    let file = std::env::var_os("DEEW_EVENTS_FILE")
        .filter(|path| !path.is_empty())
        .and_then(|path| OpenOptions::new().append(true).create(true).open(path).ok());
    let _ = SINK.set(file.map(Mutex::new));
    emit(json!({"type": "hello", "version": env!("CARGO_PKG_VERSION")}));
}

/// Whether events are written.
pub fn enabled() -> bool {
    matches!(SINK.get(), Some(Some(_)))
}

/// The line written for `value`, with the trailing newline.
fn line(value: &Value) -> String {
    format!("{value}\n")
}

fn emit(value: Value) {
    if let Some(Some(file)) = SINK.get() {
        let mut file = file.lock().expect("events file");
        let _ = file.write_all(line(&value).as_bytes());
        let _ = file.flush();
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn jobs_value(files: &[&str]) -> Value {
    json!({"type": "jobs", "files": files})
}

/// A value in tenths as a number with one decimal.
fn tenths(value: i64) -> f64 {
    value as f64 / 10.0
}

fn progress_value(
    job: usize,
    stage: Stage,
    decoder: &str,
    percent: Option<f64>,
    level: Option<Level>,
) -> Value {
    let mut value = json!({
        "type": "progress",
        "job": job,
        "stage": stage,
        "percent": percent.map(round2),
        "db": level.map(|l| l.db),
        "gating": level.and_then(|l| l.gating).map(Gating::name),
        "speech": level.and_then(|l| l.speech),
        "program": level.and_then(|l| l.program).map(tenths),
        "lra": level.and_then(|l| l.lra).map(tenths),
        "true_peak": level.and_then(|l| l.true_peak).map(tenths),
    });
    // which program decodes (`truehdd` or `harletty`), only for the decode stage
    if stage == Stage::Decode {
        value["decoder"] = json!(decoder);
    }
    value
}

fn text_value(kind: &str, text: &str) -> Value {
    json!({"type": kind, "text": text})
}

/// The file names of the jobs, in job order.
pub fn jobs(files: &[&str]) {
    if enabled() {
        emit(jobs_value(files));
    }
}

/// Progress of a job; `percent` is 0 to 100, `None` for an unknown total.
pub fn progress(
    job: usize,
    stage: Stage,
    decoder: &str,
    percent: Option<f64>,
    level: Option<Level>,
) {
    if enabled() {
        emit(progress_value(job, stage, decoder, percent, level));
    }
}

/// How a job ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobResult<'a> {
    Finished,
    /// The plain-text reason.
    Failed(&'a str),
    Stopped,
}

fn done_value(job: usize, result: JobResult, took: u64) -> Value {
    let mut value = json!({"type": "done", "job": job, "took": took});
    let (name, error) = match result {
        JobResult::Finished => ("finished", None),
        JobResult::Failed(error) => ("failed", Some(error)),
        JobResult::Stopped => ("stopped", None),
    };
    value["result"] = json!(name);
    if let Some(error) = error {
        value["error"] = json!(error);
    }
    value
}

/// The job is over after `took` whole seconds.
pub fn done(job: usize, result: JobResult, took: u64) {
    if enabled() {
        emit(done_value(job, result, took));
    }
}

/// `text` is plain text.
pub fn warning(text: &str) {
    if enabled() {
        emit(text_value("warning", text));
    }
}

/// `text` is plain text.
pub fn error(text: &str) {
    if enabled() {
        emit(text_value("error", text));
    }
}

/// A y/n question is waiting for stdin; `text` is plain text.
pub fn prompt(text: &str) {
    if enabled() {
        emit(text_value("prompt", text));
    }
}

/// The prompt got a valid answer.
pub fn answered() {
    if enabled() {
        emit(json!({"type": "answered"}));
    }
}
