use std::path::Path;

use windows::Win32::Foundation::{HWND, RECT};

/// Engine contract. v1 implementation: WebView2 (webview2.rs; ADR 0001 +
/// ADR 0008). A future in-house engine implements the same trait (ADR 0001).
/// Code outside src/engine/ depends on this trait only (invariant I4).
pub trait Mesin {
    /// Kick off async environment creation for the profile's user-data dir.
    /// Completion arrives later as `Ev::EnvReady` in `take_events`.
    fn start(&mut self, user_data_dir: &Path) -> Result<(), MesinError>;

    /// Engine events generated since the last call (drain semantics).
    fn take_events(&mut self) -> Vec<Ev>;

    /// Create a web view embedded in the given host area. Only valid once
    /// `Ev::EnvReady(Ok)` has been delivered; completion arrives as
    /// `Ev::ViewReady(id, ...)`.
    fn new_view(&mut self, id: ViewId, host: &ViewHost) -> Result<(), MesinError>;

    /// Navigate to a url.
    fn go(&self, id: ViewId, url: &str);
    fn back(&self, id: ViewId);
    fn forward(&self, id: ViewId);

    /// Re-position the view's child window (e.g. on resize).
    fn set_bounds(&self, id: ViewId, r: RECT);

    /// Show/hide the view's child window (only the active tab is visible, M2).
    fn set_visible(&self, id: ViewId, visible: bool);

    /// Move keyboard focus into the view.
    fn focus(&self, id: ViewId);

    /// Freeze the view: JS, timers and WebSockets stop, GPU resources released.
    fn suspend(&mut self, id: ViewId);

    /// Release the view's renderer entirely; the next navigation reloads.
    fn discard(&mut self, id: ViewId);

    /// Persist pending state to disk. Call before dropping the engine.
    fn flush(&mut self);
}

/// Identifies one live web view inside the engine. A handle, NOT the COM
/// object: COM types never leave src/engine/ (I4).
pub type ViewId = u32;

/// Host area a web view is embedded into (M1: child HWND region of a Window).
pub struct ViewHost {
    pub hwnd: HWND,
    pub bounds: RECT,
}

/// Engine-originated events. The owning Window drains them in its message
/// loop (ADR 0008); deferred actions are per-window, so I5 holds.
#[derive(Debug)]
pub enum Ev {
    /// Environment finished creating (error text on failure).
    EnvReady(Result<(), String>),
    /// View finished creating for the given id.
    ViewReady(ViewId, Result<(), String>),
    /// Page document title changed.
    Title(ViewId, String),
    /// Page source changed (flag: new top-level document).
    Source(ViewId, String, bool),
    /// Navigation started.
    Loading(ViewId),
    /// Navigation finished (flag: success).
    Loaded(ViewId, bool),
    /// History changed: (can_go_back, can_go_forward).
    Nav(ViewId, bool, bool),
    /// A page asked for a new window (popup / target=_blank). The engine
    /// already handled it; the app decides what to do with the uri.
    NewWindow(ViewId, String),
    /// The view's browser process died; the view is unusable.
    Crash(ViewId),
    /// The page asked for an omnibox shortcut (Ctrl+L / Alt+D / F6, ADR 0011).
    FocusBar(ViewId),
}

#[derive(Debug)]
pub enum MesinError {
    /// Environment is not ready yet (or failed to start).
    NotReady,
    /// COM call failed.
    Com(String),
}
