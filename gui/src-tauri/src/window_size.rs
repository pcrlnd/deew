//! Remembers the size of the main window in `gui_web.window_size`: applied at
//! startup, saved by a worker thread once a resize has settled.

use deew_gui_core::cli;
use deew_gui_core::settings::WindowSize;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use tauri::{LogicalSize, Monitor, PhysicalPosition, WebviewWindow};

/// How long the size has to stay the same before it is saved.
const SETTLE: Duration = Duration::from_secs(2);

/// Managed state: the resize events of the main window ping the worker.
pub struct ResizePing(Sender<()>);

impl ResizePing {
    /// Cheap and file-free, called from the window event handler.
    pub fn ping(&self) {
        let _ = self.0.send(());
    }
}

/// The current inner size in logical pixels, or `None` while the window is
/// maximized, minimized, fullscreen or has no size (nothing to remember).
fn current_size(window: &WebviewWindow) -> Option<WindowSize> {
    if window.is_maximized().ok()? || window.is_minimized().ok()? || window.is_fullscreen().ok()? {
        return None;
    }
    let physical = window.inner_size().ok()?;
    if physical.width == 0 || physical.height == 0 {
        return None;
    }
    let logical = physical.to_logical::<f64>(window.scale_factor().ok()?);
    Some(WindowSize {
        width: logical.width.round() as u32,
        height: logical.height.round() as u32,
    })
}

/// The monitor of the window, else the primary one.
fn monitor_of(window: &WebviewWindow) -> Option<Monitor> {
    match window.current_monitor() {
        Ok(Some(monitor)) => Some(monitor),
        _ => window.primary_monitor().ok().flatten(),
    }
}

/// The wanted size, limited to the work area of the monitor (logical pixels)
/// so a size saved on a bigger screen still fits.
fn limited(monitor: Option<&Monitor>, wanted: WindowSize) -> WindowSize {
    let Some(monitor) = monitor else {
        return wanted;
    };
    let area = monitor
        .work_area()
        .size
        .to_logical::<f64>(monitor.scale_factor());
    WindowSize {
        width: wanted.width.min(area.width.floor() as u32),
        height: wanted.height.min(area.height.floor() as u32),
    }
}

/// The top left corner (physical pixels) that centres a window of `size` in
/// the work area of the monitor, never left of or above its origin.
fn centred(monitor: &Monitor, size: WindowSize) -> PhysicalPosition<i32> {
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let offset = |free: u32, used: u32| {
        let used = (f64::from(used) * scale).round() as i64;
        ((i64::from(free) - used) / 2).max(0) as i32
    };
    PhysicalPosition::new(
        area.position.x + offset(area.size.width, size.width),
        area.position.y + offset(area.size.height, size.height),
    )
}

/// Sizes and centres the (still hidden) window and starts the worker. Returns
/// nothing to manage when the worker cannot start. The applied size counts as
/// saved, so the limited size is not written by itself.
pub fn setup(window: &WebviewWindow, configured: WindowSize) -> Option<ResizePing> {
    let monitor = monitor_of(window);
    let applied = limited(monitor.as_ref(), configured);
    // Always applied, even for the default size: the native title bar
    // (`set_decorations`) can change the inner size of the window, which would
    // then differ from the saved one without the user resizing anything.
    let size = LogicalSize::new(f64::from(applied.width), f64::from(applied.height));
    if let Err(e) = window.set_size(size) {
        log::warn!("could not set the window size: {e}");
    }
    // `center()` is not used: the new size is not applied at once on a hidden
    // window (GTK) or is asynchronous (macOS), so it would centre the old size.
    let centred = match &monitor {
        Some(monitor) => window.set_position(centred(monitor, applied)),
        None => window.center(),
    };
    if let Err(e) = centred {
        log::warn!("could not centre the window: {e}");
    }
    let (tx, rx) = channel();
    let worker = window.clone();
    std::thread::Builder::new()
        .name("window-size".into())
        .spawn(move || watch(&worker, &rx, applied))
        .map_err(|e| log::warn!("could not start the window size watcher: {e}"))
        .ok()?;
    Some(ResizePing(tx))
}

/// Waits for a resize, then for the size to stay unchanged for [`SETTLE`], and
/// saves it when it differs from the last saved one. Ends with the channel.
fn watch(window: &WebviewWindow, rx: &Receiver<()>, mut saved: WindowSize) {
    while rx.recv().is_ok() {
        loop {
            match rx.recv_timeout(SETTLE) {
                Ok(()) => {}
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let Some(size) = current_size(window) else {
            continue;
        };
        if size != saved {
            match cli::save_window_size(size) {
                Ok(()) => saved = size,
                Err(e) => log::warn!("could not save the window size: {e}"),
            }
        }
    }
}
