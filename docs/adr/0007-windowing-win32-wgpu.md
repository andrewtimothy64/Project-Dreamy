# ADR 0007 — Raw Win32 windowing, wgpu 31, raw-window-handle

Status: Accepted

## Context
The shell is custom (ADR 0002) and the HWND is consumed by two parties: the
wgpu surface now, and the WebView2 child window from M1. winit would add a
dependency plus an abstraction layer over window management that Madify
already demonstrates with the same `windows`-crate version (0.62).

## Decision
- Window management is raw Win32 via the `windows` crate (0.62), mirroring
  Madify's proven main.rs patterns: per-monitor-v2 DPI, WNDCLASSW, a single
  message loop routed by HWND, window state in GWLP_USERDATA.
- wgpu is pinned to 31.x. The surface is created through
  `Instance::create_surface(Hwnd)`, where `Hwnd` (a raw `isize`, NOT the
  HWND type — wgpu requires Send+Sync) implements both `HasWindowHandle`
  and `HasDisplayHandle` (see notes below).
- `raw-window-handle` 0.6 is added as a dependency: zero-dependency crate,
  the standard handle contract of the Rust GUI ecosystem (winit uses it too).
- `request_adapter` / `request_device` are driven by a hand-rolled `block_on`
  (no-op waker + `Instance::poll_all` + 1 ms spin, 15 s budget). Dreamy has
  no async runtime.
- Rendering is on-demand (WM_PAINT / WM_SIZE only): zero GPU work at idle.

## Consequences
- All Win32 knowledge lives in src/app/window.rs + src/app/app.rs; later ADRs
  may relocate it.
- If wgpu moves its surface-target contract again, the blast radius is the
  `Hwnd` wrapper in window.rs.
- A hung adapter enumeration fails clean after 15 s instead of hanging.

## Implementation notes (M0, verified against the actual toolchain)

Pin-drift lessons — do not re-derive these; they cost three build rounds.

### wgpu 31.0.1
- `Instance::new(InstanceDescriptor::new_without_display_handle())` —
  `InstanceDescriptor` has **no** `Default` impl.
- `adapter.request_device(&DeviceDescriptor)` — one argument; the trace-dir
  parameter no longer exists.
- `Surface::get_current_texture()` returns the enum `CurrentSurfaceTexture`
  (`Success` / `Suboptimal` / `Timeout` / `Occluded` / `Outdated` / `Lost` /
  `Validation`). Presenting is **explicit**: after `Queue::submit`, call
  `Queue::present(SurfaceTexture)` (by value). Dropping a `SurfaceTexture`
  without presenting it **discards** the frame (`texture_discard`) — this
  silently produces a blank (white) window.
- `RenderPassColorAttachment` requires `depth_slice: Option<u32>` — use
  `None` for 2D color attachments.
- `Instance::poll_all(bool)` is what advances `request_adapter` /
  `request_device` futures (driven inside `block_on`).
- `Instance::create_surface(target: impl Into<SurfaceTarget>)` — the safe
  path requires the type to implement **both** `HasWindowHandle` and
  `HasDisplayHandle` (it is matched to `SurfaceTarget::DisplayAndWindow`).
  A window-only variant exists (`SurfaceTarget::Window` via
  `from_window_without_display`) but requires the display to be supplied
  through `InstanceDescriptor::display`; not worth it for a single window.
- `Surface::get_default_config(adapter, w, h)` returns `None` when the
  chosen adapter cannot present to the window's monitor (observed on a
  machine with a virtual display adapter + iGPU: "adapter tidak mendukung
  surface"). Fix: create the HWND first, then walk all
  `enumerate_adapters()` results and use the first adapter whose
  `Window::create` succeeds.

### raw-window-handle 0.6.2
- Trait methods: `HasWindowHandle::window_handle() ->
  Result<WindowHandle<'_>, HandleError>` and
  `HasDisplayHandle::display_handle() -> Result<DisplayHandle<'_>,
  HandleError>`. (0.5's `raw_window_handle()` is gone.)
- Handles are built with `WindowHandle::borrow_raw(RawWindowHandle)` (unsafe)
  + `Win32WindowHandle::new(NonZeroIsize)`.
- `HandleError` variants: `NotSupported`, `Unavailable` (non-exhaustive).
  There is no `Unsupported`.
- rwh 0.6.2 DOES have a Windows display handle: the empty struct
  `WindowsDisplayHandle` (`RawDisplayHandle::Windows`). `Hwnd` returns
  `DisplayHandle::borrow_raw(RawDisplayHandle::Windows(WindowsDisplayHandle::new()))`
  from `display_handle()`. NOTE: returning `Err(HandleError::NotSupported)`
  instead FAILS at runtime — wgpu 31 routes the safe path through
  `SurfaceTarget::DisplayAndWindow` and propagates the display error as
  `CreateSurfaceError` (observed: "the underlying handle cannot be
  represented using the types in this crate"). The D3D12 backend consumes
  only the window handle; the display handle is the empty Windows one.

### windows 0.62.2
- Symbol moves between 0.62.x: `MessageBoxW` / `MB_*` left
  `Win32::UI::Controls::Dialogs`; `LoadCursorW` / `IDC_ARROW` left
  `Win32::Graphics::Gdi`; `HINSTANCE` is not in `windows::core`. Keep shell
  imports minimal and lean on type inference instead of chasing paths:
  `GetModuleHandleW` returns `HMODULE`, converted with `Into::into` at the
  `HINSTANCE` use sites; the class cursor stays NULL (custom icon arrives
  with build.rs at M1/M8); GUI error dialogs are deferred to M1 (M0 logs).
- Every Win32 function is `unsafe` — call sites need unsafe blocks (or live
  inside an unsafe fn).
- More symbol moves (hit in M1.1): `GetSystemMetricsForDpi` lives in
  `Win32::UI::HiDpi` (NOT WindowsAndMessaging, which only has
  `GetSystemMetrics`), and `ScreenToClient` / `ClientToScreen` live in
  `Win32::Graphics::Gdi`.
