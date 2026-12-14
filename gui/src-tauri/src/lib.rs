use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use deew_gui_core::cli;
use deew_gui_core::info::{self, Gate, InfoSession};
use deew_gui_core::probe::ProbeResult;
use deew_gui_core::pty_session::{self, PtySession, SpawnConfig};
use deew_gui_core::settings::{GuiSettings, SettingsView, ThemeMode, TitleBar};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_log::{Target, TargetKind};
use tauri_plugin_opener::OpenerExt;

mod window_size;

/// Messages streamed to the frontend while deew runs.
#[derive(Clone, Serialize)]
#[serde(tag = "event", content = "data", rename_all = "camelCase")]
enum RunEvent {
    /// Raw terminal output, base64 encoded.
    Output(String),
    /// One raw event line (JSON) that the CLI wrote to its events file.
    /// Only sent when the run was started with `native`.
    Progress(String),
    /// The process ended. `code` is its exit code.
    Exit { code: Option<i32> },
}

struct ActiveSession {
    id: u64,
    session: PtySession,
}

/// The one running deew process, if any.
#[derive(Default)]
struct Runner(Mutex<Option<ActiveSession>>);

/// The one running Utilities command (`deew -v` and the like), if any. It has
/// its own pseudo-terminal, independent of the encode's.
#[derive(Default)]
struct InfoRunner(Mutex<Option<ActiveInfo>>);

struct ActiveInfo {
    id: u64,
    session: InfoSession,
}

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

fn lock(runner: &Runner) -> Result<std::sync::MutexGuard<'_, Option<ActiveSession>>, String> {
    runner
        .0
        .lock()
        .map_err(|_| "internal error: state poisoned".to_string())
}

fn info_lock(runner: &InfoRunner) -> Result<std::sync::MutexGuard<'_, Option<ActiveInfo>>, String> {
    runner
        .0
        .lock()
        .map_err(|_| "internal error: state poisoned".to_string())
}

/// Starts deew inside a pseudo-terminal and streams its output to
/// `on_output`. Returns as soon as the process is started; the end of the
/// process is reported as [`RunEvent::Exit`]. With `native` the CLI also
/// reports structured events, sent as [`RunEvent::Progress`].
#[tauri::command]
async fn run_deew(
    app: AppHandle,
    runner: State<'_, Runner>,
    args: Vec<String>,
    cols: u16,
    rows: u16,
    native: bool,
    on_output: Channel<RunEvent>,
) -> Result<(), String> {
    let mut active = lock(&runner)?;
    if active.is_some() {
        return Err("deew is already running".into());
    }
    // Refused while `-gt` / `-gc` runs.
    let gate = app.state::<Arc<Gate>>();
    gate.begin_encode()?;
    let id = NEXT_SESSION_ID.fetch_add(1, Ordering::SeqCst);

    let config = SpawnConfig {
        program: cli::sidecar_path()?,
        args,
        cols,
        rows,
        // deew writes to the current directory by default; a GUI app has no
        // meaningful one (`/` on macOS, `/usr/bin` for a deb), so use $HOME.
        cwd: app.path().home_dir().ok(),
        env: vec![("COLORTERM".into(), "truecolor".into())],
        events: native,
    };

    let output = on_output.clone();
    let events = on_output.clone();
    let exit_app = app.clone();
    let session = pty_session::spawn(
        config,
        move |bytes| {
            let _ = output.send(RunEvent::Output(BASE64.encode(bytes)));
        },
        move |line| {
            let _ = events.send(RunEvent::Progress(line.to_string()));
        },
        move |code| {
            // Free the slot before announcing the end, so that the frontend
            // can start the next run right away.
            if let Ok(mut active) = lock(&exit_app.state::<Runner>())
                && active.as_ref().is_some_and(|a| a.id == id)
            {
                *active = None;
            }
            exit_app.state::<Arc<Gate>>().end_encode();
            let _ = on_output.send(RunEvent::Exit { code: Some(code) });
        },
    );
    let session = match session {
        Ok(session) => session,
        Err(e) => {
            gate.end_encode();
            return Err(e);
        }
    };
    *active = Some(ActiveSession { id, session });
    Ok(())
}

/// Starts one allowlisted Utilities command (`flag`, e.g. `-v`) in its own
/// pseudo-terminal while an encode may be running, and streams its output
/// like [`run_deew`] does. `-gt` and `-gc` are refused during an encode.
#[tauri::command]
async fn run_info(
    app: AppHandle,
    runner: State<'_, InfoRunner>,
    gate: State<'_, Arc<Gate>>,
    flag: String,
    cols: u16,
    rows: u16,
    on_output: Channel<RunEvent>,
) -> Result<(), String> {
    let mut active = info_lock(&runner)?;
    let id = NEXT_SESSION_ID.fetch_add(1, Ordering::SeqCst);
    let output = on_output.clone();
    let exit_app = app.clone();
    let session = info::spawn_info(
        &gate,
        None,
        &flag,
        (cols, rows),
        app.path().home_dir().ok(),
        move |bytes| {
            let _ = output.send(RunEvent::Output(BASE64.encode(bytes)));
        },
        move |code| {
            if let Ok(mut active) = info_lock(&exit_app.state::<InfoRunner>())
                && active.as_ref().is_some_and(|a| a.id == id)
            {
                *active = None;
            }
            let _ = on_output.send(RunEvent::Exit { code: Some(code) });
        },
    )?;
    *active = Some(ActiveInfo { id, session });
    Ok(())
}

/// Tells the Utilities command the new size of its terminal.
#[tauri::command]
async fn resize_info(runner: State<'_, InfoRunner>, cols: u16, rows: u16) -> Result<(), String> {
    match info_lock(&runner)?.as_ref() {
        Some(active) => active.session.resize(cols, rows),
        None => Ok(()),
    }
}

/// Stops the running Utilities command.
#[tauri::command]
async fn stop_info(runner: State<'_, InfoRunner>) -> Result<(), String> {
    if let Some(active) = info_lock(&runner)?.as_mut() {
        active.session.stop();
    }
    Ok(())
}

/// Sends the Utilities terminal's replies (e.g. the ConPTY cursor position
/// report) and keystrokes to the running utility.
#[tauri::command]
async fn write_info(runner: State<'_, InfoRunner>, data: String) -> Result<(), String> {
    match info_lock(&runner)?.as_mut() {
        Some(active) => active.session.write(data.as_bytes()),
        None => Ok(()),
    }
}

/// Sends keystrokes typed into the terminal to the running process.
#[tauri::command]
async fn write_stdin(runner: State<'_, Runner>, data: String) -> Result<(), String> {
    match lock(&runner)?.as_mut() {
        Some(active) => active.session.write(data.as_bytes()),
        None => Ok(()),
    }
}

/// Tells the running process the new size of the terminal.
#[tauri::command]
async fn resize(runner: State<'_, Runner>, cols: u16, rows: u16) -> Result<(), String> {
    match lock(&runner)?.as_ref() {
        Some(active) => active.session.resize(cols, rows),
        None => Ok(()),
    }
}

/// Stops the running process (Ctrl+C, then kill after a grace period).
#[tauri::command]
async fn stop(runner: State<'_, Runner>) -> Result<(), String> {
    if let Some(active) = lock(&runner)?.as_mut() {
        active.session.stop();
    }
    Ok(())
}

/// The `[defaults.bitrates]` of the config next to the CLI (key -> kbps).
/// Empty when there is no CLI, config or table: nothing the UI has to show.
#[tauri::command]
async fn default_bitrates() -> std::collections::BTreeMap<String, i64> {
    tauri::async_runtime::spawn_blocking(cli::default_bitrates)
        .await
        .unwrap_or_default()
}

/// Probes the inputs (directories are expanded like the CLI does) with the
/// ffprobe that the deew config points to. Runs on a blocking thread so the
/// UI never waits for it.
#[tauri::command]
async fn probe_inputs(inputs: Vec<String>, track_index: String) -> Result<ProbeResult, String> {
    tauri::async_runtime::spawn_blocking(move || cli::probe_inputs(&inputs, &track_index))
        .await
        .map_err(|e| format!("probing failed: {e}"))?
}

/// The `[gui_web]` settings of the config next to the CLI (defaults when missing).
#[tauri::command]
async fn gui_settings() -> SettingsView {
    tauri::async_runtime::spawn_blocking(cli::gui_settings)
        .await
        .unwrap_or_default()
}

/// Saves the `[gui_web]` settings into the config next to the CLI.
#[tauri::command]
async fn save_gui_settings(settings: GuiSettings) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || cli::save_gui_settings(&settings))
        .await
        .map_err(|e| format!("saving the settings failed: {e}"))?
}

/// Saves only `gui_web.theme` into the config next to the CLI.
#[tauri::command]
async fn save_gui_theme(theme: ThemeMode) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || cli::save_gui_theme(theme))
        .await
        .map_err(|e| format!("saving the theme failed: {e}"))?
}

/// Whether the deew CLI is present (the Utilities menu greys out most
/// entries without it).
#[tauri::command]
async fn cli_found() -> bool {
    tauri::async_runtime::spawn_blocking(cli::cli_found)
        .await
        .unwrap_or(true)
}

/// The version of the deew CLI that the GUI runs (`deew -v`).
#[tauri::command]
async fn cli_version() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(cli::cli_version)
        .await
        .map_err(|e| format!("version check failed: {e}"))?
}

fn external_navigation_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::<R>::new("external-navigation")
        .on_navigation(|webview, url| {
            let is_internal_host = matches!(
                url.host_str(),
                Some("localhost") | Some("127.0.0.1") | Some("tauri.localhost") | Some("::1")
            );

            let is_internal = url.scheme() == "tauri" || is_internal_host;

            if is_internal {
                return true;
            }

            let is_external_link = matches!(url.scheme(), "http" | "https" | "mailto" | "tel");

            if is_external_link {
                log::info!("opening external link in system browser: {}", url);
                let _ = webview.opener().open_url(url.as_str(), None::<&str>);
                return false;
            }

            true
        })
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::LogDir { file_name: None }),
                ])
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(external_navigation_plugin())
        .manage(Runner::default())
        .manage(InfoRunner::default())
        .manage(Arc::new(Gate::default()))
        .invoke_handler(tauri::generate_handler![
            run_deew,
            write_stdin,
            resize,
            stop,
            run_info,
            resize_info,
            write_info,
            stop_info,
            probe_inputs,
            default_bitrates,
            cli_version,
            cli_found,
            gui_settings,
            save_gui_settings,
            save_gui_theme
        ])
        .setup(|app| {
            // An old-layout config is updated by the CLI before it is read.
            if let Some(message) = cli::migrate_config().message() {
                log::warn!("{message}");
                eprintln!("{message}");
            }
            match app.get_webview_window("main") {
                Some(window) => {
                    let title = format!("deew-gui {}", app.package_info().version);
                    if let Err(e) = window.set_title(&title) {
                        log::warn!("could not set the window title: {e}");
                    }
                    let settings = cli::gui_settings().settings;
                    if settings.title_bar == TitleBar::Native
                        && let Err(e) = window.set_decorations(true)
                    {
                        log::warn!("could not enable the native window border: {e}");
                    }
                    // After the border: its size changes the window's.
                    if let Some(ping) = window_size::setup(&window, settings.window_size) {
                        app.manage(ping);
                    }
                    let scaling = settings.scaling;
                    if scaling != 100
                        && let Err(e) = window.set_zoom(f64::from(scaling) / 100.0)
                    {
                        log::warn!("could not set the window zoom: {e}");
                    }
                }
                None => log::warn!("main window not found, keeping the default title"),
            }
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if webview.label() == "main" && matches!(payload.event(), PageLoadEvent::Finished) {
                log::info!("main webview finished loading");
                let _ = webview.window().show();
            }
        })
        .on_window_event(|window, event| {
            if window.label() == "main"
                && matches!(event, WindowEvent::Resized(_))
                && let Some(ping) = window.try_state::<window_size::ResizePing>()
            {
                ping.ping();
            }
            // Do not leave an encode running behind a closed window.
            if matches!(event, WindowEvent::Destroyed)
                && let Ok(mut active) = lock(&window.state::<Runner>())
            {
                active.take();
            }
            if matches!(event, WindowEvent::Destroyed)
                && let Ok(mut active) = info_lock(&window.state::<InfoRunner>())
            {
                active.take();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_events_match_the_frontend_protocol() {
        let output = serde_json::to_value(RunEvent::Output("aGk=".into())).unwrap();
        assert_eq!(
            output,
            serde_json::json!({"event": "output", "data": "aGk="})
        );
        let progress =
            serde_json::to_value(RunEvent::Progress(r#"{"type":"done","job":0}"#.into())).unwrap();
        assert_eq!(
            progress,
            serde_json::json!({"event": "progress", "data": "{\"type\":\"done\",\"job\":0}"})
        );
        let exit = serde_json::to_value(RunEvent::Exit { code: Some(2) }).unwrap();
        assert_eq!(
            exit,
            serde_json::json!({"event": "exit", "data": {"code": 2}})
        );
    }
}
