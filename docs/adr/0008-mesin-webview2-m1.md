# ADR 0008 — M1 engine binding: async readiness, per-window event queue

Status: Accepted

## Context
WebView2 (ADR 0001) creates its environment and controllers asynchronously:
`CreateCoreWebView2EnvironmentWithOptions` / `CreateCoreWebView2Controller`
complete in a callback on the UI thread, not at the call site — M0's `Mesin`
trait assumed synchronous creation. And rule R1 forbids global/static mutable
state, so Madify's `post` / `post_to` (global APPS map + thread-local) cannot
be ported as-is.

## Decision
- The `Mesin` contract (mesin.rs) is revised for async readiness:
  - `start(user_data_dir)` kicks off environment creation; completion arrives
    as `Ev::EnvReady(Ok/Err)` in the engine's event queue.
  - `new_view(id, host)` kicks off controller creation in the host HWND
    region; completion arrives as `Ev::ViewReady(id, Ok/Err)`.
  - Views are identified by `ViewId` (u32, chosen by the app). COM objects
    never leave `src/engine/` (I4): no `ICoreWebView2*` in `Ev` or in trait
    signatures.
  - `MesinError` becomes an enum: `NotReady`, `Com(String)`.
  - `ViewHost` carries the host HWND plus the initial bounds (child HWND
    region of a Window). The placeholder `View` struct is removed; `ViewId`
    replaces it.
- Event delivery: the engine owns a plain `Vec<Ev>` queue. The COM callbacks
  (same STA thread as the message loop) push into it through a raw pointer to
  the engine, which is heap-stable inside the owning `Window` (allocated once
  via `Box::into_raw`, never moved). `Window::drain_events` pulls the queue
  after each `DispatchMessageW`, routed by GWLP_USERDATA — per-window, so I5
  holds when M6 adds more windows.
- M1 hook set (minimal): DocumentTitleChanged, SourceChanged,
  NavigationStarting, NavigationCompleted, HistoryChanged,
  NewWindowRequested (always handled: non-user-initiated popups blocked,
  user-initiated surfaced as `Ev::NewWindow` — M2 opens a tab), and
  ProcessFailed (browser process exited → `Ev::Crash` — M5 discards the tab).
  Ad blocking, DoH, UA identity, downloads, favicons, audio and extensions are
  NOT wired (M3 / M5 / M7 / X1).
- Environment options stay at defaults in M1 (no browser arguments, no
  language override, extensions disabled); revisit in M3 (privacy) and X1
  (extensions).
- The view child window is positioned by the app via `set_bounds`: below the
  SHELL_TOP strip, filling the rest of the client area; relaid out on
  WM_SIZE / WM_DPICHANGED.

## Consequences
- `Window` owns a `WebView2Mesin` plus the tab list; the engine event queue is
  per-window (single default profile until M4).
- The raw-pointer bridge is safe only because: single STA thread, the engine
  is heap-stable inside `Window`, and `View::drop` → `ctl.Close()` releases
  the event handlers before the queue dies (field drop order: views before
  env).
- One live environment per profile (I2) — the LRU-1 cache across profiles is
  M4; until then each window owns its own environment.

## Implementation notes (webview2-com 0.39.1, hit in M1.2)

- The `webview2_com::*` glob imports its own `Result` (1-arg alias). In
  `impl Mesin` methods that return `MesinError`, write
  `std::result::Result<(), MesinError>` explicitly.
- Completed-handler callbacks deliver `Option<ICoreWebView2*>` — use
  `ok_or_else(|| E_POINTER.into())`, there is no `.ok()` on `Option`.
- `HSTRING::from(&Path)` works directly; no `.as_path()` dance needed on a
  `&Path` receiver.
