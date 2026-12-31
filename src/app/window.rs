use std::num::NonZeroIsize;
use std::path::Path;

use raw_window_handle::{
    DisplayHandle, HasDisplayHandle, HasWindowHandle, HandleError, RawDisplayHandle,
    RawWindowHandle, Win32WindowHandle, WindowHandle, WindowsDisplayHandle,
};
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, ScreenToClient};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::tab::Tab;
use crate::engine::mesin::{Ev, Mesin, ViewHost, ViewId};
use crate::log;
use crate::engine::webview2::WebView2Mesin;
use crate::ui::{Shell, ShellHit};

const CLEAR: wgpu::Color = wgpu::Color { r: 0.08, g: 0.08, b: 0.08, a: 1.0 };

/// Area shell di puncak jendela (px logis @96 dpi): baris tab (38) + toolbar (56).
const SHELL_TOP: i32 = 94;

#[derive(Clone, Copy)]
struct Hwnd(isize);

impl HasWindowHandle for Hwnd {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let nz = NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        unsafe {
            Ok(WindowHandle::borrow_raw(RawWindowHandle::Win32(
                Win32WindowHandle::new(nz),
            )))
        }
    }
}

impl HasDisplayHandle for Hwnd {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        unsafe {
            Ok(DisplayHandle::borrow_raw(RawDisplayHandle::Windows(
                WindowsDisplayHandle::new(),
            )))
        }
    }
}

pub struct Window {
    hwnd: HWND,
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    dpi: u32,
    tabs: Vec<Tab>,
    active: usize,
    mesin: WebView2Mesin,
    shell: Shell,
    url_buffer: String,
}

impl Window {
    pub fn create(
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        hwnd: HWND,
    ) -> Result<Self, String> {
        let surface = instance
            .create_surface(Hwnd(hwnd.0 as isize))
            .map_err(|e| format!("wgpu surface: {e}"))?;
        let (mut w, mut h) = client_size(hwnd);
        if w == 0 || h == 0 {
            (w, h) = (1280, 720);
        }
        let config = surface
            .get_default_config(adapter, w, h)
            .ok_or_else(|| "adapter tidak mendukung surface".to_string())?;
        surface.configure(device, &config);
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        let mut shell = Shell::new(
            std::sync::Arc::new(device.clone()),
            std::sync::Arc::new(queue.clone()),
            config.format,
        );
        shell.set_size(w, h, dpi);
        Ok(Window {
            hwnd,
            device: device.clone(),
            queue: queue.clone(),
            surface,
            dpi,
            tabs: Vec::new(),
            active: 0,
            mesin: WebView2Mesin::new(),
            shell,
            url_buffer: String::new(),
        })
    }

    pub fn on_message(&mut self, hwnd: HWND, msg: u32, _wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_NCCALCSIZE if _wp.0 != 0 => {
                let p = unsafe { &mut *(lp.0 as *mut NCCALCSIZE_PARAMS) };
                let top = p.rgrc[0].top;
                let _ = unsafe { DefWindowProcW(hwnd, msg, _wp, lp) };
                let framed =
                    (unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32) & WS_CAPTION.0 == WS_CAPTION.0;
                p.rgrc[0].top =
                    top + if framed && unsafe { IsZoomed(hwnd).as_bool() } { Self::frame_px(hwnd) } else { 0 };
                Some(LRESULT(0))
            }
            WM_NCHITTEST => {
                let r = unsafe { DefWindowProcW(hwnd, msg, _wp, lp) };
                if r.0 as u32 != HTCLIENT {
                    return Some(r);
                }
                Some(LRESULT(self.hit_test(hwnd, lp) as isize))
            }
            WM_DPICHANGED => {
                self.dpi = ((_wp.0 as u32) & 0xffff).max(96);
                let r = unsafe { &*(lp.0 as *const RECT) };
                let _ = unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                Some(LRESULT(0))
            }
            WM_GETMINMAXINFO => {
                let d = self.dpi.max(96) as i32;
                unsafe {
                    let mmi = &mut *(lp.0 as *mut MINMAXINFO);
                    mmi.ptMinTrackSize = POINT { x: 480 * d / 96, y: 360 * d / 96 };
                }
                Some(LRESULT(0))
            }
            WM_SIZE => {
                self.resize(lp.0 as u16 as u32, (lp.0 >> 16) as u16 as u32);
                self.layout_views();
                // WM_SIZE juga datang dari maximize/restore: sinkronkan glyph
                // caption (\u{25a1} <-> \u{2750}) lewat IsZoomed, bukan wParam.
                let zoomed = unsafe { IsZoomed(hwnd).as_bool() };
                if zoomed != self.shell.is_maximized() {
                    self.shell.set_maximized(zoomed);
                    self.invalidate();
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                // lParam di sini sudah koordinat client (beda WM_NCHITTEST).
                let (x, y) = point(lp);
                let hit = self.shell.hit_test(x as f32, y as f32);
                if self.shell.is_menu_open() && hit.is_none() {
                    self.close_menu();
                    return Some(LRESULT(0));
                }
                match hit {
                    Some(ShellHit::UrlBar) => {
                        self.close_menu();
                        self.start_url_edit();
                    }
                    Some(ShellHit::Back) => {
                        self.close_menu();
                        if let Some(id) = self.active_view() {
                            self.mesin.back(id);
                        }
                    }
                    Some(ShellHit::Forward) => {
                        self.close_menu();
                        if let Some(id) = self.active_view() {
                            self.mesin.forward(id);
                        }
                    }
                    Some(ShellHit::Reload) => {
                        self.close_menu();
                        self.reload_active();
                    }
                    Some(ShellHit::Menu) => {
                        self.shell.toggle_menu();
                        // Geser bounds view agar panel menu tidak tertutup child HWND.
                        self.layout_views();
                        self.invalidate();
                    }
                    Some(ShellHit::Minimize) => {
                        self.close_menu();
                        let _ = unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
                    }
                    Some(ShellHit::Maximize) => {
                        self.close_menu();
                        let cmd = if unsafe { IsZoomed(hwnd).as_bool() } { SW_RESTORE } else { SW_MAXIMIZE };
                        let _ = unsafe { ShowWindow(hwnd, cmd) };
                    }
                    Some(ShellHit::Close) => {
                        let _ = unsafe { DestroyWindow(hwnd) };
                    }
                    Some(ShellHit::MenuReload) => {
                        self.close_menu();
                        self.reload_active();
                    }
                    Some(ShellHit::MenuHome) => {
                        self.close_menu();
                        self.go_home();
                    }
                    None => {}
                }
                Some(LRESULT(0))
            }
            WM_CHAR if self.shell.is_editing() => {
                if let Some(ch) = char::from_u32(_wp.0 as u32).filter(|c| !c.is_control()) {
                    self.url_buffer.push(ch);
                    self.invalidate();
                }
                Some(LRESULT(0))
            }
            WM_KEYDOWN if self.shell.is_editing() => {
                if _wp.0 == VK_RETURN.0 as usize {
                    if let Some(url) = to_url(&self.url_buffer) {
                        if let Some(id) = self.active_view() {
                            self.mesin.go(id, &url);
                        }
                    }
                    self.stop_url_edit();
                } else if _wp.0 == VK_ESCAPE.0 as usize {
                    self.stop_url_edit();
                } else if _wp.0 == VK_BACK.0 as usize {
                    self.url_buffer.pop();
                    self.invalidate();
                }
                Some(LRESULT(0))
            }
            WM_KILLFOCUS if self.shell.is_editing() => {
                self.shell.set_editing(false);
                self.url_buffer.clear();
                self.invalidate();
                Some(LRESULT(0))
            }
            WM_PAINT => {
                log("msg: WM_PAINT masuk");
                let mut ps = PAINTSTRUCT::default();
                let _ = unsafe { BeginPaint(hwnd, &mut ps) };
                self.render();
                let _ = unsafe { EndPaint(hwnd, &ps) };
                log("msg: WM_PAINT keluar");
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_DESTROY => {
                log("msg: WM_DESTROY (jendela ditutup)");
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    PostQuitMessage(0);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    pub fn start_engine(&mut self, data_dir: &Path) {
        let dir = data_dir.join("mesin");
        log(&format!("start_engine: {}", dir.display()));
        if let Err(e) = self.mesin.start(&dir) {
            log(&format!("start_engine GAGAL: {e:?}"));
            eprintln!("Dreamy: mesin gagal dinyalakan: {e:?}");
            return;
        }
        self.tabs.push(Tab::new(String::from("https://www.bing.com")));
    }

    pub fn drain_events(&mut self) {
        for ev in self.mesin.take_events() {
            self.apply(ev);
        }
    }

    fn apply(&mut self, ev: Ev) {
        log(&format!("ev: {ev:?}"));
        match ev {
            Ev::EnvReady(Ok(())) => {
                for i in 0..self.tabs.len() {
                    self.ensure_view(i);
                }
            }
            Ev::EnvReady(Err(e)) => eprintln!("Dreamy: environment WebView2 gagal: {e}"),
            Ev::ViewReady(id, Ok(())) => {
                self.attach(id as usize, id);
            }
            Ev::ViewReady(id, Err(e)) => {
                if let Some(t) = self.tabs.get_mut(id as usize) {
                    t.cancel_view();
                }
                eprintln!("Dreamy: view {id} gagal: {e}");
            }
            Ev::Title(id, t) => {
                if let Some(i) = self.tab_with_view(id) {
                    self.tabs[i].set_title(t);
                    if i == self.active {
                        let title = self.tabs[i].title().to_string();
                        unsafe {
                            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(title));
                        }
                        // Judul tab aktif digambar shell: redraw agar ikut berubah.
                        self.invalidate();
                    }
                }
            }
            Ev::Source(id, url, _) => {
                if let Some(i) = self.tab_with_view(id) {
                    self.tabs[i].set_url(url);
                    if i == self.active {
                        self.invalidate();
                    }
                }
            }
            Ev::Nav(id, back, fwd) => {
                if self.tab_with_view(id) == Some(self.active) {
                    self.shell.set_enabled(back, fwd);
                    self.invalidate();
                }
            }
            Ev::Loading(_) | Ev::Loaded(..) => {}
            Ev::NewWindow(_, uri) => eprintln!("Dreamy: popup diblokir: {uri}"),
            Ev::Crash(id) => eprintln!("Dreamy: renderer view {id} mati"),
        }
    }

    fn tab_with_view(&self, id: ViewId) -> Option<usize> {
        self.tabs.iter().position(|t| t.view() == Some(id))
    }

    fn ensure_view(&mut self, i: usize) {
        let want = match self.tabs.get_mut(i) {
            Some(t) => t.request_view(),
            None => false,
        };
        if !want {
            return;
        }
        let (w, h) = client_size(self.hwnd);
        let r = self.view_rect(w as i32, h as i32);
        let host = ViewHost { hwnd: self.hwnd, bounds: r };
        log(&format!("new_view: tab {i}"));
        if let Err(e) = self.mesin.new_view(i as ViewId, &host) {
            if let Some(t) = self.tabs.get_mut(i) {
                t.cancel_view();
            }
            log(&format!("new_view GAGAL: {e:?}"));
            eprintln!("Dreamy: new_view gagal: {e:?}");
        }
    }

    fn attach(&mut self, i: usize, id: ViewId) {
        let url = match self.tabs.get_mut(i) {
            Some(t) => {
                t.set_view(Some(id));
                t.url().to_string()
            }
            None => return,
        };
        self.mesin.go(id, &url);
        self.layout_views();
        self.mesin.focus(id);
    }

    /// Bounds view (px client). Saat menu terbuka, view dipotong hanya pada
    /// pita kanan selebar panel (child HWND WebView2 melukis di atas wgpu):
    /// halaman tetap penuh di bagian kiri dan tidak terdorong ke bawah.
    fn view_rect(&self, w: i32, h: i32) -> RECT {
        let strip = (self.dpi as i32) * SHELL_TOP / 96;
        let mut r = RECT { left: 0, top: strip, right: w, bottom: h };
        if let Some((x, _, pw)) = self.shell.menu_band() {
            let band = (x + pw).max(0).min(w);
            if band >= w {
                r.right = x.max(0).min(w);
            }
        }
        r
    }

    fn layout_views(&mut self) {
        if self.tabs.iter().all(|t| t.view().is_none()) {
            return;
        }
        let (w, h) = client_size(self.hwnd);
        let r = self.view_rect(w as i32, h as i32);
        for t in self.tabs.iter() {
            if let Some(id) = t.view() {
                self.mesin.set_bounds(id, r);
            }
        }
    }

    fn hit_test(&self, hwnd: HWND, lp: LPARAM) -> u32 {
        let (x, y) = client_xy(hwnd, lp);
        let strip = self.dpi as i32 * SHELL_TOP / 96;
        if y >= strip {
            return HTCLIENT;
        }
        if self.shell.hit_test(x as f32, y as f32).is_some() {
            return HTCLIENT;
        }
        let edge = Self::frame_px(hwnd);
        if !unsafe { IsZoomed(hwnd).as_bool() } && y < edge * 2 / 3 {
            let mut r = RECT::default();
            unsafe { let _ = GetClientRect(hwnd, &mut r); };
            return if x < edge * 2 { HTTOPLEFT } else if x > r.right - edge * 2 { HTTOPRIGHT } else { HTTOP };
        }
        HTCAPTION
    }

    fn active_view(&self) -> Option<ViewId> {
        self.tabs.get(self.active).and_then(|t| t.view())
    }

    fn reload_active(&mut self) {
        let Some(id) = self.active_view() else { return };
        let Some(url) = self.tabs.get(self.active).map(|t| t.url().to_string()) else { return };
        if !url.is_empty() {
            self.mesin.go(id, &url);
        }
    }

    fn go_home(&mut self) {
        if let Some(id) = self.active_view() {
            self.mesin.go(id, "https://www.bing.com");
        }
    }

    fn close_menu(&mut self) {
        if self.shell.is_menu_open() {
            self.shell.set_menu_open(false);
            // Kembalikan bounds view yang digeser saat menu dibuka.
            self.layout_views();
            self.invalidate();
        }
    }

    fn start_url_edit(&mut self) {
        self.close_menu();
        let url = self.tabs.get(self.active).map(|t| t.url().to_string()).unwrap_or_default();
        self.url_buffer = url;
        self.shell.set_editing(true);
        self.invalidate();
        let _ = unsafe { SetFocus(Some(self.hwnd)) };
    }

    fn stop_url_edit(&mut self) {
        self.shell.set_editing(false);
        self.url_buffer.clear();
        if let Some(id) = self.active_view() {
            self.mesin.focus(id);
        }
        self.invalidate();
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn frame_px(hwnd: HWND) -> i32 {
        let d = unsafe { GetDpiForWindow(hwnd) }.max(96);
        unsafe { GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) }
    }

    fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        let mut config = self.surface.get_configuration().expect("surface terkonfigurasi");
        config.width = w;
        config.height = h;
        self.surface.configure(&self.device, &config);
        self.shell.set_size(w, h, self.dpi);
    }

    fn render(&mut self) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            _ => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let url_text = if self.shell.is_editing() {
            self.url_buffer.clone()
        } else {
            self.tabs.get(self.active).map(|t| t.url().to_string()).unwrap_or_default()
        };
        let tab_title = self.tabs.get(self.active).map(|t| t.title().to_string()).unwrap_or_default();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Shell Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(CLEAR),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            self.shell.draw(&mut pass, &url_text, &tab_title);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }
}

fn to_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let has_scheme = lower.contains("://")
        || ["about:", "data:"].iter().any(|p| lower.starts_with(p));
    Some(if has_scheme { s.to_string() } else { format!("https://{s}") })
}

fn point(l: LPARAM) -> (i32, i32) {
    (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32)
}

fn client_xy(hwnd: HWND, l: LPARAM) -> (i32, i32) {
    let (x, y) = point(l);
    let mut p = POINT { x, y };
    unsafe { let _ = ScreenToClient(hwnd, &mut p); }
    (p.x, p.y)
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    unsafe {
        let mut r = RECT::default();
        let _ = GetClientRect(hwnd, &mut r);
        ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32)
    }
}

pub(crate) unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    let user = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if user != 0 {
        let win = &mut *(user as *mut Window);
        if let Some(result) = win.on_message(hwnd, msg, wp, lp) {
            return result;
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::to_url;

    #[test]
    fn adds_https_when_scheme_is_missing() {
        assert_eq!(to_url(" bing.com ").as_deref(), Some("https://bing.com"));
        assert_eq!(to_url("localhost:8080").as_deref(), Some("https://localhost:8080"));
    }

    #[test]
    fn keeps_existing_scheme_and_rejects_blank() {
        assert_eq!(to_url("HTTP://a.test").as_deref(), Some("HTTP://a.test"));
        assert_eq!(to_url("about:blank").as_deref(), Some("about:blank"));
        assert_eq!(to_url("   "), None);
    }
}
