use std::num::NonZeroIsize;
use std::path::Path;

use raw_window_handle::{
    DisplayHandle, HasDisplayHandle, HasWindowHandle, HandleError, RawDisplayHandle,
    RawWindowHandle, Win32WindowHandle, WindowHandle, WindowsDisplayHandle,
};
use windows::core::HSTRING;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, ClientToScreen, InvalidateRect, PAINTSTRUCT, ScreenToClient};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::menu::{AppMenu, MenuCommand};
use super::tab::Tab;
use crate::engine::mesin::{Ev, Mesin, ViewHost, ViewId};
use crate::log;
use crate::engine::webview2::WebView2Mesin;
use crate::ui::{Shell, ShellHit};

// crate `windows` 0.62 tidak mengekspos GlobalFree (hanya windows-sys),
// jadi deklarasikan sendiri seperti GetCurrentThreadId di app.rs.
#[link(name = "kernel32")]
extern "system" {
    fn GlobalFree(hmem: HGLOBAL) -> HGLOBAL;
}

const CLEAR: wgpu::Color = wgpu::Color { r: 0.08, g: 0.08, b: 0.08, a: 1.0 };

/// Area shell di puncak jendela (px logis @96 dpi): baris tab (38) + toolbar (56).
const SHELL_TOP: i32 = 94;

const WM_SHOW_MENU: u32 = WM_APP + 1;

/// Halaman awal lokal (New Tab). Ditampilkan di address bar sebagai
/// `about:newtab`; navigasi sebenarnya memakai data URL (lihat `navigate_url`).
const HOME_URL: &str = "about:newtab";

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
    /// Kursor edit address bar, dalam jumlah karakter (bukan byte).
    url_cursor: usize,
    /// Jangkar seleksi: rentang terpilih = antara `url_anchor` dan `url_cursor`.
    url_anchor: usize,
    url_dragging: bool,
    ctrl_down: bool,
    shift_down: bool,
    alt_down: bool,
    next_view_id: ViewId,
    env_ready: bool,
    /// Tab yang baru ditutup, (url, judul) — untuk Ctrl+Shift+T (M2).
    closed_tabs: Vec<(String, String)>,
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
            url_cursor: 0,
            url_anchor: 0,
            url_dragging: false,
            ctrl_down: false,
            shift_down: false,
            alt_down: false,
            next_view_id: 0,
            env_ready: false,
            closed_tabs: Vec::new(),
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
                match hit {
                    Some(ShellHit::UrlBar) => {
                        if self.shell.is_editing() {
                            let idx = self.shell.url_char_at(x as f32, &self.url_buffer);
                            self.url_cursor = idx;
                            self.url_anchor = idx;
                            self.invalidate();
                        } else {
                            self.start_url_edit();
                        }
                        self.url_dragging = true;
                    }
                    Some(ShellHit::Tab(i)) => self.activate(i),
                    Some(ShellHit::TabClose(i)) => self.close_tab(i),
                    Some(ShellHit::NewTab) => self.new_tab(),
                    Some(ShellHit::Back) => {
                        if let Some(id) = self.active_view() {
                            self.mesin.back(id);
                        }
                    }
                    Some(ShellHit::Forward) => {
                        if let Some(id) = self.active_view() {
                            self.mesin.forward(id);
                        }
                    }
                    Some(ShellHit::Reload) => {
                        self.reload_active();
                    }
                    Some(ShellHit::Menu) => {
                        let _ = unsafe { PostMessageW(Some(hwnd), WM_SHOW_MENU, WPARAM(0), LPARAM(0)) };
                    }
                    Some(ShellHit::Minimize) => {
                        let _ = unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
                    }
                    Some(ShellHit::Maximize) => {
                        let cmd = if unsafe { IsZoomed(hwnd).as_bool() } { SW_RESTORE } else { SW_MAXIMIZE };
                        let _ = unsafe { ShowWindow(hwnd, cmd) };
                    }
                    Some(ShellHit::Close) => {
                        let _ = unsafe { DestroyWindow(hwnd) };
                    }
                    None => {}
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONDBLCLK => {
                let (x, y) = point(lp);
                // Double-click tab: pin/unpin (M2).
                if let Some(ShellHit::Tab(i)) = self.shell.hit_test(x as f32, y as f32) {
                    self.toggle_pin(i);
                    return Some(LRESULT(0));
                }
                if self.shell.hit_test(x as f32, y as f32) == Some(ShellHit::UrlBar) {
                    if !self.shell.is_editing() {
                        self.start_url_edit();
                    }
                    let idx = self.shell.url_char_at(x as f32, &self.url_buffer);
                    let (start, end) = word_range_at(&self.url_buffer, idx);
                    self.url_anchor = start;
                    self.url_cursor = end;
                    self.url_dragging = true;
                    self.invalidate();
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE if self.shell.is_editing() && self.url_dragging => {
                let (x, y) = point(lp);
                if self.shell.hit_test(x as f32, y as f32) == Some(ShellHit::UrlBar) {
                    self.url_cursor = self.shell.url_char_at(x as f32, &self.url_buffer);
                    self.invalidate();
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP if self.shell.is_editing() => {
                self.url_dragging = false;
                Some(LRESULT(0))
            }
            WM_MBUTTONDOWN => {
                // Klik tengah tab menutupnya (M2) — kecuali tab pinned.
                let (x, y) = point(lp);
                if let Some(ShellHit::Tab(i)) = self.shell.hit_test(x as f32, y as f32) {
                    if self.tabs.get(i).is_some_and(|t| !t.is_pinned()) {
                        self.close_tab(i);
                    }
                }
                Some(LRESULT(0))
            }
            WM_CHAR if self.shell.is_editing() => {
                if let Some(ch) = char::from_u32(_wp.0 as u32).filter(|c| !c.is_control()) {
                    self.insert_char(ch);
                    self.invalidate();
                }
                Some(LRESULT(0))
            }
            WM_KEYDOWN => {
                let key = _wp.0;
                match key {
                    k if k == VK_CONTROL.0 as usize => self.ctrl_down = true,
                    k if k == VK_SHIFT.0 as usize => self.shift_down = true,
                    k if k == VK_MENU.0 as usize => self.alt_down = true,
                    _ => {}
                }
                // Shortcut tab berlaku walau address bar sedang diedit.
                if self.ctrl_down && self.shift_down && key == VK_T.0 as usize {
                    self.reopen_closed();
                    return Some(LRESULT(0));
                } else if self.ctrl_down && self.shift_down && key == VK_P.0 as usize {
                    let a = self.active;
                    self.toggle_pin(a);
                    return Some(LRESULT(0));
                } else if self.ctrl_down && key == VK_T.0 as usize {
                    self.new_tab();
                    return Some(LRESULT(0));
                } else if self.ctrl_down && key == VK_W.0 as usize {
                    let a = self.active;
                    self.close_tab(a);
                    return Some(LRESULT(0));
                } else if self.ctrl_down && key == VK_TAB.0 as usize {
                    self.cycle_tab(if self.shift_down { -1 } else { 1 });
                    return Some(LRESULT(0));
                } else if self.ctrl_down && (0x31..=0x39).contains(&key) {
                    self.switch_tab(key - 0x31);
                    return Some(LRESULT(0));
                }
                if !self.shell.is_editing() {
                    // Seperti Brave: Ctrl+L / Alt+D / F6 fokus ke address bar.
                    let focus_bar = (self.ctrl_down && key == VK_L.0 as usize)
                        || (self.alt_down && key == VK_D.0 as usize)
                        || key == VK_F6.0 as usize;
                    if focus_bar {
                        self.start_url_edit();
                        return Some(LRESULT(0));
                    }
                    return None;
                }
                if self.ctrl_down && key == VK_A.0 as usize {
                    self.url_anchor = 0;
                    self.url_cursor = self.url_buffer.chars().count();
                } else if self.ctrl_down && key == VK_C.0 as usize {
                    let _ = self.copy_text(&self.selected_text());
                } else if self.ctrl_down && key == VK_X.0 as usize {
                    if self.has_selection() && self.copy_text(&self.selected_text()) {
                        self.delete_range();
                    }
                } else if self.ctrl_down && key == VK_V.0 as usize {
                    if let Some(text) = self.paste_text() {
                        self.insert_str(&text);
                    }
                } else if self.ctrl_down && key == VK_LEFT.0 as usize {
                    self.move_word(-1, self.shift_down);
                } else if self.ctrl_down && key == VK_RIGHT.0 as usize {
                    self.move_word(1, self.shift_down);
                } else if self.ctrl_down && key == VK_BACK.0 as usize {
                    self.delete_word_before();
                } else if self.ctrl_down && key == VK_DELETE.0 as usize {
                    self.delete_word_after();
                } else if key == VK_RETURN.0 as usize {
                    if let Some(url) = to_url(&self.url_buffer) {
                        if let Some(id) = self.active_view() {
                            self.mesin.go(id, &navigate_url(&url));
                        }
                    }
                    self.stop_url_edit();
                } else if key == VK_ESCAPE.0 as usize {
                    self.stop_url_edit();
                } else if key == VK_BACK.0 as usize {
                    self.delete_before();
                } else if key == VK_DELETE.0 as usize {
                    self.delete_after();
                } else if key == VK_LEFT.0 as usize {
                    self.move_cursor(-1, self.shift_down);
                } else if key == VK_RIGHT.0 as usize {
                    self.move_cursor(1, self.shift_down);
                } else if key == VK_HOME.0 as usize {
                    if self.shift_down {
                        self.url_cursor = 0;
                    } else {
                        self.url_cursor = 0;
                        self.url_anchor = 0;
                    }
                } else if key == VK_END.0 as usize {
                    if self.shift_down {
                        self.url_cursor = self.url_buffer.chars().count();
                    } else {
                        self.url_cursor = self.url_buffer.chars().count();
                        self.url_anchor = self.url_cursor;
                    }
                }
                self.invalidate();
                Some(LRESULT(0))
            }
            WM_KEYUP => {
                match _wp.0 {
                    k if k == VK_CONTROL.0 as usize => self.ctrl_down = false,
                    k if k == VK_SHIFT.0 as usize => self.shift_down = false,
                    k if k == VK_MENU.0 as usize => self.alt_down = false,
                    _ => {}
                }
                None
            }
            WM_KILLFOCUS if self.shell.is_editing() => {
                self.shell.set_editing(false);
                self.url_buffer.clear();
                self.url_cursor = 0;
                self.url_anchor = 0;
                self.url_dragging = false;
                self.ctrl_down = false;
                self.shift_down = false;
                self.alt_down = false;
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
        let id = self.next_view_id;
        self.next_view_id += 1;
        self.tabs.push(Tab::new(id, HOME_URL.to_string()));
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
                self.env_ready = true;
                for i in 0..self.tabs.len() {
                    self.ensure_view(i);
                }
            }
            Ev::EnvReady(Err(e)) => eprintln!("Dreamy: environment WebView2 gagal: {e}"),
            Ev::ViewReady(id, Ok(())) => match self.tab_with_id(id) {
                Some(i) => self.attach(i, id),
                // Tab ditutup sebelum view-nya jadi: jangan biarkan controller yatim.
                None => self.mesin.discard(id),
            },
            Ev::ViewReady(id, Err(e)) => {
                if let Some(i) = self.tab_with_id(id) {
                    if let Some(t) = self.tabs.get_mut(i) {
                        t.cancel_view();
                    }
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
                // Judul tab non-aktif juga digambar strip: redraw apa pun tabnya.
                if self.tab_with_view(id).is_some() {
                    self.invalidate();
                }
            }
            Ev::Source(id, url, _) => {
                if let Some(i) = self.tab_with_view(id) {
                    // Data URL NTP tidak boleh bocor ke address bar.
                    let display = if url.starts_with("data:text/html") {
                        HOME_URL.to_string()
                    } else {
                        url
                    };
                    self.tabs[i].set_url(display);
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
            Ev::FocusBar(id) => {
                if self.tab_with_view(id) == Some(self.active) && !self.shell.is_editing() {
                    self.start_url_edit();
                }
            }
            Ev::Loading(id) => {
                if self.tab_with_view(id) == Some(self.active) {
                    self.shell.set_loading(true);
                    self.invalidate();
                }
            }
            Ev::Loaded(id, _) => {
                if self.tab_with_view(id) == Some(self.active) {
                    self.shell.set_loading(false);
                    self.invalidate();
                }
            }
            Ev::NewWindow(_, uri) => eprintln!("Dreamy: popup diblokir: {uri}"),
            Ev::Crash(id) => eprintln!("Dreamy: renderer view {id} mati"),
        }
    }

    fn tab_with_view(&self, id: ViewId) -> Option<usize> {
        self.tabs.iter().position(|t| t.view() == Some(id))
    }

    fn tab_with_id(&self, id: ViewId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id() == id)
    }

    fn ensure_view(&mut self, i: usize) {
        let want = match self.tabs.get_mut(i) {
            Some(t) => t.request_view(),
            None => false,
        };
        if !want {
            return;
        }
        let id = match self.tabs.get(i) {
            Some(t) => t.id(),
            None => return,
        };
        let (w, h) = client_size(self.hwnd);
        let r = self.view_rect(w as i32, h as i32);
        let host = ViewHost { hwnd: self.hwnd, bounds: r };
        log(&format!("new_view: tab {i}"));
        if let Err(e) = self.mesin.new_view(id, &host) {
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
        self.mesin.go(id, &navigate_url(&url));
        self.layout_views();
        self.mesin.focus(id);
    }

    /// Bounds view (px client): seluruh area di bawah strip shell.
    fn view_rect(&self, w: i32, h: i32) -> RECT {
        let strip = (self.dpi as i32) * SHELL_TOP / 96;
        RECT { left: 0, top: strip, right: w, bottom: h }
    }

    fn layout_views(&mut self) {
        if self.tabs.iter().all(|t| t.view().is_none()) {
            return;
        }
        let (w, h) = client_size(self.hwnd);
        let r = self.view_rect(w as i32, h as i32);
        for (i, t) in self.tabs.iter().enumerate() {
            if let Some(id) = t.view() {
                self.mesin.set_visible(id, i == self.active);
                if i == self.active {
                    self.mesin.set_bounds(id, r);
                }
            }
        }
    }

    fn new_tab(&mut self) {
        self.new_tab_with(HOME_URL.to_string());
    }

    fn new_tab_with(&mut self, url: String) -> usize {
        let id = self.next_view_id;
        self.next_view_id += 1;
        self.tabs.push(Tab::new(id, url));
        let idx = self.tabs.len() - 1;
        self.activate(idx);
        if self.env_ready {
            self.ensure_view(idx);
        }
        idx
    }

    fn activate(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        // Klik tab yang sudah aktif: jangan reset state Nav/loading sampai
        // event berikutnya; cukup batalkan edit address bar bila sedang edit.
        if i == self.active && !self.shell.is_editing() {
            return;
        }
        self.active = i;
        self.show_active();
    }

    /// Tampilkan tab aktif: reset loading/Nav, layout (visibilitas + bounds),
    /// fokus, redraw. Dipakai `activate` dan `close_tab` — close tidak boleh
    /// lewat guard `i == self.active`, karena indeksnya bisa sama padahal
    /// tab-nya sudah berganti (view lama tersembunyi akan tetap tersembunyi).
    fn show_active(&mut self) {
        self.shell.set_loading(false);
        self.shell.set_enabled(false, false);
        if self.shell.is_editing() {
            self.stop_url_edit();
        }
        self.layout_views();
        if let Some(id) = self.active_view() {
            self.mesin.focus(id);
        }
        self.invalidate();
    }

    fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.tabs.len() <= 1 {
            // Tab terakhir diganti NTP baru, bukan jendela kosong.
            let old = self.tabs.remove(0);
            if let Some(id) = old.view() {
                self.mesin.discard(id);
            }
            self.new_tab();
            return;
        }
        let tab = self.tabs.remove(i);
        if let Some(id) = tab.view() {
            self.mesin.discard(id);
        }
        self.closed_tabs.push((tab.url().to_string(), tab.title().to_string()));
        self.active = active_after_close(self.active, i, self.tabs.len());
        self.show_active();
    }

    fn reopen_closed(&mut self) {
        let Some((url, title)) = self.closed_tabs.pop() else { return };
        let idx = self.new_tab_with(url);
        if let Some(t) = self.tabs.get_mut(idx) {
            t.set_title(title);
        }
        self.invalidate();
    }

    fn cycle_tab(&mut self, dir: isize) {
        if self.tabs.is_empty() {
            return;
        }
        let n = self.tabs.len() as isize;
        self.activate(((self.active as isize + dir).rem_euclid(n)) as usize);
    }

    fn switch_tab(&mut self, i: usize) {
        if i < self.tabs.len() {
            self.activate(i);
        }
    }

    /// Pin/unpin tab lalu urutkan ulang: pinned selalu di kiri, urutan
    /// relatif antar-kelompok tidak berubah. Tab aktif mengikuti id-nya.
    fn toggle_pin(&mut self, i: usize) {
        let Some(tab) = self.tabs.get_mut(i) else { return };
        tab.set_pinned(!tab.is_pinned());
        let active_id = self.tabs.get(self.active).map(|t| t.id());
        let mut pinned_tabs = Vec::new();
        let mut rest = Vec::new();
        for t in self.tabs.drain(..) {
            if t.is_pinned() {
                pinned_tabs.push(t);
            } else {
                rest.push(t);
            }
        }
        pinned_tabs.append(&mut rest);
        self.tabs = pinned_tabs;
        let new_active = active_id
            .and_then(|id| self.tabs.iter().position(|t| t.id() == id))
            .unwrap_or(0);
        self.activate(new_active);
        self.invalidate();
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
            self.mesin.go(id, &navigate_url(&url));
        }
    }

    fn go_home(&mut self) {
        if let Some(id) = self.active_view() {
            self.mesin.go(id, &navigate_url(HOME_URL));
        }
    }

    /// Jangkar menu dalam koordinat layar; fokus ditarik dari webview supaya
    /// tombol panah/Esc bekerja di menu.
    fn open_menu(&mut self) -> POINT {
        let (x, y) = self.shell.menu_anchor();
        let mut anchor = POINT { x, y };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut anchor);
            let _ = SetFocus(Some(self.hwnd));
        }
        anchor
    }

    fn run_menu(&mut self, command: Option<MenuCommand>) {
        match command {
            Some(MenuCommand::Reload) => self.reload_active(),
            Some(MenuCommand::Home) => self.go_home(),
            None => {}
        }
        if let Some(id) = self.active_view() {
            self.mesin.focus(id);
        }
    }

    fn start_url_edit(&mut self) {
        let url = self.tabs.get(self.active).map(|t| t.url().to_string()).unwrap_or_default();
        // Di New Tab address bar mulai kosong (placeholder), seperti Brave.
        self.url_buffer = if url == HOME_URL { String::new() } else { url };
        // Klik pertama: select-all (ketikan mengganti URL lama, bukan menempel di ujungnya).
        self.url_anchor = 0;
        self.url_cursor = self.url_buffer.chars().count();
        self.url_dragging = false;
        self.ctrl_down = false;
        self.shift_down = false;
        self.alt_down = false;
        self.shell.set_editing(true);
        self.invalidate();
        let _ = unsafe { SetFocus(Some(self.hwnd)) };
    }

    fn stop_url_edit(&mut self) {
        self.shell.set_editing(false);
        self.url_buffer.clear();
        self.url_cursor = 0;
        self.url_anchor = 0;
        self.url_dragging = false;
        self.ctrl_down = false;
        self.shift_down = false;
        self.alt_down = false;
        if let Some(id) = self.active_view() {
            self.mesin.focus(id);
        }
        self.invalidate();
    }

    fn cursor_byte(&self) -> usize {
        self.url_buffer
            .char_indices()
            .nth(self.url_cursor)
            .map(|(i, _)| i)
            .unwrap_or(self.url_buffer.len())
    }

    fn selection_range(&self) -> (usize, usize) {
        (self.url_anchor.min(self.url_cursor), self.url_anchor.max(self.url_cursor))
    }

    fn has_selection(&self) -> bool {
        self.url_anchor != self.url_cursor
    }

    fn selected_text(&self) -> String {
        let (start, end) = self.selection_range();
        let from = self.url_buffer.char_indices().nth(start).map(|(i, _)| i).unwrap_or(self.url_buffer.len());
        let to = self.url_buffer.char_indices().nth(end).map(|(i, _)| i).unwrap_or(self.url_buffer.len());
        self.url_buffer[from..to].to_string()
    }

    fn move_cursor(&mut self, delta: isize, extend: bool) {
        if !extend && self.has_selection() {
            // Tanpa Shift: panah pertama hanya memindah ke tepi seleksi.
            self.url_cursor = if delta < 0 { self.selection_range().0 } else { self.selection_range().1 };
            self.url_anchor = self.url_cursor;
            return;
        }
        let count = self.url_buffer.chars().count();
        self.url_cursor = (self.url_cursor as isize + delta).clamp(0, count as isize) as usize;
        if !extend {
            self.url_anchor = self.url_cursor;
        }
    }

    fn insert_char(&mut self, ch: char) {
        self.insert_str(&ch.to_string());
    }

    fn insert_str(&mut self, text: &str) {
        self.delete_range();
        let byte = self.cursor_byte();
        self.url_buffer.insert_str(byte, text);
        self.url_cursor += text.chars().count();
        self.url_anchor = self.url_cursor;
    }

    fn delete_range(&mut self) {
        if !self.has_selection() {
            return;
        }
        let (start, end) = self.selection_range();
        let from = self.url_buffer.char_indices().nth(start).map(|(i, _)| i).unwrap_or(self.url_buffer.len());
        let to = self.url_buffer.char_indices().nth(end).map(|(i, _)| i).unwrap_or(self.url_buffer.len());
        self.url_buffer.drain(from..to);
        self.url_cursor = start;
        self.url_anchor = start;
    }

    fn delete_before(&mut self) {
        if self.has_selection() {
            self.delete_range();
            return;
        }
        if self.url_cursor == 0 {
            return;
        }
        let Some((byte, ch)) = self.url_buffer.char_indices().nth(self.url_cursor - 1) else {
            return;
        };
        self.url_buffer.drain(byte..byte + ch.len_utf8());
        self.url_cursor -= 1;
    }

    fn delete_after(&mut self) {
        if self.has_selection() {
            self.delete_range();
            return;
        }
        let Some((byte, ch)) = self.url_buffer.char_indices().nth(self.url_cursor) else {
            return;
        };
        self.url_buffer.drain(byte..byte + ch.len_utf8());
    }

    fn move_word(&mut self, dir: isize, extend: bool) {
        if !extend && self.has_selection() {
            self.url_cursor = if dir < 0 { self.selection_range().0 } else { self.selection_range().1 };
            self.url_anchor = self.url_cursor;
            return;
        }
        self.url_cursor = if dir < 0 {
            word_left(&self.url_buffer, self.url_cursor)
        } else {
            word_right(&self.url_buffer, self.url_cursor)
        };
        if !extend {
            self.url_anchor = self.url_cursor;
        }
    }

    fn delete_word_before(&mut self) {
        if self.has_selection() {
            self.delete_range();
            return;
        }
        let target = word_left(&self.url_buffer, self.url_cursor);
        if target == self.url_cursor {
            return;
        }
        let from = self.url_buffer.char_indices().nth(target).map(|(i, _)| i).unwrap_or(self.url_buffer.len());
        let to = self.cursor_byte();
        self.url_buffer.drain(from..to);
        self.url_cursor = target;
        self.url_anchor = target;
    }

    fn delete_word_after(&mut self) {
        if self.has_selection() {
            self.delete_range();
            return;
        }
        let target = word_right(&self.url_buffer, self.url_cursor);
        if target == self.url_cursor {
            return;
        }
        let from = self.cursor_byte();
        let to = self.url_buffer.char_indices().nth(target).map(|(i, _)| i).unwrap_or(self.url_buffer.len());
        self.url_buffer.drain(from..to);
        self.url_anchor = self.url_cursor;
    }

    fn copy_text(&self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let bytes = wide.len() * 2;
        unsafe {
            let Ok(hglobal) = GlobalAlloc(GMEM_MOVEABLE, bytes) else { return false };
            let ptr = GlobalLock(hglobal);
            if ptr.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr as *mut u16, wide.len());
            let _ = GlobalUnlock(hglobal);
            let result = OpenClipboard(Some(self.hwnd))
                .and_then(|_| EmptyClipboard())
                .and_then(|_| SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hglobal.0))))
                .map(|_| ());
            let _ = CloseClipboard();
            if result.is_err() {
                let _ = GlobalFree(hglobal);
            }
            result.is_ok()
        }
    }

    fn paste_text(&self) -> Option<String> {
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
                return None;
            }
            OpenClipboard(Some(self.hwnd)).ok()?;
            let result = (|| -> Option<String> {
                let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
                let hglobal = HGLOBAL(handle.0);
                let ptr = GlobalLock(hglobal);
                if ptr.is_null() {
                    return None;
                }
                let mut units = Vec::new();
                let mut i = 0usize;
                while *(ptr as *const u16).add(i) != 0 {
                    units.push(*(ptr as *const u16).add(i));
                    i += 1;
                }
                let _ = GlobalUnlock(hglobal);
                Some(
                    String::from_utf16_lossy(&units)
                        .chars()
                        .map(|c| if c == '\r' || c == '\n' || c.is_control() { ' ' } else { c })
                        .collect(),
                )
            })();
            let _ = CloseClipboard();
            result
        }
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
        // New Tab: address bar kosong, bukan `about:newtab`.
        let url_text = if url_text == HOME_URL { String::new() } else { url_text };
        let (sel_a, sel_b) = self.selection_range();
        let selected = self.has_selection();
        self.shell.set_selected(selected);
        let url_edit = if self.shell.is_editing() {
            Some((selected, sel_b, sel_a))
        } else {
            None
        };
        let tabs: Vec<(String, bool, bool)> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| (t.title().to_string(), i == self.active, t.is_pinned()))
            .collect();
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
            self.shell.draw(&mut pass, &url_text, &tabs, url_edit);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
    }
}

/// New Tab lokal: grid shortcut statis + kotak cari tengah (penempatan
/// seperti Brave, tanpa stats/ads/news/VPN — itu bukan fitur privasi).
/// Konten halaman, bukan UI shell: digambar WebView2, jadi tidak kena
/// airspace seperti panel menu lama.
const NTP_TEMPLATE: &str = r#"<!DOCTYPE html><html lang="id"><head><meta charset="utf-8"><title>New Tab</title><style>body{margin:0;min-height:100vh;color:#eee;font-family:"Segoe UI",Arial,sans-serif;background-color:#081a2e;background-image:radial-gradient(rgba(255,255,255,.7) 1px,transparent 1.3px),radial-gradient(rgba(255,255,255,.45) 1px,transparent 1.3px),radial-gradient(1200px 520px at 20% -10%,rgba(0,229,255,.38),transparent 60%),radial-gradient(1000px 460px at 80% -10%,rgba(124,58,237,.38),transparent 60%),radial-gradient(900px 420px at 50% 0%,rgba(45,212,191,.32),transparent 55%),linear-gradient(#081a2e,#0a2540 45%,#071626);background-size:90px 90px,140px 140px,auto,auto,auto,auto}main{max-width:720px;margin:14vh auto 40px;padding:0 24px;text-align:center}#clock{font-size:clamp(72px,14vw,110px);font-weight:300;line-height:1.1;letter-spacing:2px;margin:0}#sub{color:#cfe3f5;font-size:16px;margin:10px 0 36px}form{display:flex;gap:8px;max-width:560px;margin:0 auto}input{flex:1;padding:14px 20px;border-radius:28px;border:1px solid rgba(255,255,255,.25);background:rgba(10,20,35,.75);color:#eee;font-size:16px}button{padding:14px 22px;border-radius:28px;border:0;background:#2f6fed;color:#fff;font-size:16px;cursor:pointer}.grid{display:flex;flex-wrap:wrap;justify-content:center;gap:24px;margin-top:36px}.tile{display:block;width:84px;text-align:center;color:#eee;text-decoration:none;padding:14px 8px;border-radius:14px;background:rgba(10,20,35,.65);border:1px solid rgba(255,255,255,.08)}.tile:hover{background:rgba(30,45,65,.8)}.badge{display:inline-flex;width:48px;height:48px;border-radius:50%;align-items:center;justify-content:center;background:#2b3a4d;font-size:20px;font-weight:600}p.foot{margin-top:40px;color:rgba(255,255,255,.55);font-size:13px}</style></head><body><main><div id="clock">__CLOCK__</div><p id="sub">__GREETING__ &middot; __DATE__</p><form action="https://www.bing.com/search" method="get"><input name="q" placeholder="Cari atau masukkan alamat" autofocus><button type="submit">Cari</button></form><div class="grid"><a class="tile" href="https://www.google.com"><span class="badge">G</span><br>Google</a><a class="tile" href="https://www.youtube.com"><span class="badge">Y</span><br>YouTube</a><a class="tile" href="https://mail.google.com"><span class="badge">M</span><br>Gmail</a><a class="tile" href="https://www.bing.com"><span class="badge">B</span><br>Bing</a><a class="tile" href="https://github.com"><span class="badge">G</span><br>GitHub</a><a class="tile" href="https://en.wikipedia.org"><span class="badge">W</span><br>Wikipedia</a></div><p class="foot">Halaman awal Dreamy &mdash; shortcut statis, tanpa pelacak.</p><script>var HARI=['Minggu','Senin','Selasa','Rabu','Kamis','Jumat','Sabtu'];var BULAN=['Januari','Februari','Maret','April','Mei','Juni','Juli','Agustus','September','Oktober','November','Desember'];function salam(j){return j>=5&&j<=10?'Selamat pagi':j<=15?'Selamat siang':j<=18?'Selamat sore':'Selamat malam';}function tick(){var d=new Date();var h=d.getHours();document.getElementById('clock').textContent=(h<10?'0':'')+h+':'+((d.getMinutes()<10?'0':'')+d.getMinutes());document.getElementById('sub').textContent=salam(h)+' - '+HARI[d.getDay()]+', '+d.getDate()+' '+BULAN[d.getMonth()]+' '+d.getFullYear();}tick();setInterval(tick,5000);</script></main></body></html>"#;

const HARI_ID: [&str; 7] = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];
const BULAN_ID: [&str; 12] = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];

/// Batas ucapan (jam lokal): 05-10 pagi, 11-15 siang, 16-18 sore, selebihnya malam.
fn greeting_for_hour(hour: u32) -> &'static str {
    match hour {
        5..=10 => "Selamat pagi",
        11..=15 => "Selamat siang",
        16..=18 => "Selamat sore",
        _ => "Selamat malam",
    }
}

/// (jam "HH:MM", ucapan, "Hari, tanggal Bulan tahun") untuk jam lokal sekarang.
/// Jam awal saja; JS di halaman menghidupkannya tiap 5 detik.
fn now_parts() -> Option<(String, String, String)> {
    // windows 0.62: GetLocalTime (SystemInformation) mengembalikan SYSTEMTIME by value.
    let st = unsafe { GetLocalTime() };
    if st.wMonth == 0 || st.wMonth > 12 || st.wDayOfWeek > 6 {
        return None;
    }
    Some((
        format!("{:02}:{:02}", st.wHour, st.wMinute),
        greeting_for_hour(st.wHour as u32).to_string(),
        format!("{}, {} {} {}", HARI_ID[st.wDayOfWeek as usize], st.wDay, BULAN_ID[(st.wMonth as usize) - 1], st.wYear),
    ))
}

/// `about:newtab` diterjemahkan ke data URL NTP; URL lain lewat apa adanya.
fn navigate_url(url: &str) -> String {
    if url == HOME_URL {
        ntp_data_url()
    } else {
        url.to_string()
    }
}

fn ntp_html() -> String {
    let (clock, greeting, date) = now_parts()
        .unwrap_or_else(|| ("00:00".to_string(), "Selamat malam".to_string(), String::new()));
    NTP_TEMPLATE
        .replace("__CLOCK__", &clock)
        .replace("__GREETING__", &greeting)
        .replace("__DATE__", &date)
}

fn ntp_data_url() -> String {
    let mut out = String::from("data:text/html;charset=utf-8,");
    for ch in ntp_html().chars() {
        match ch {
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '"' => out.push_str("%22"),
            ' ' => out.push_str("%20"),
            '\n' => out.push_str("%0A"),
            _ => out.push(ch),
        }
    }
    out
}

fn to_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    let has_scheme = lower.contains("://")
        || ["about:", "data:"].iter().any(|p| lower.starts_with(p));
    if has_scheme {
        return Some(s.to_string());
    }
    // Tanpa titik dan tanpa port: kata kunci, bukan domain -> cari (Bing).
    if !s.contains('.') && !s.contains(':') {
        return Some(format!("https://www.bing.com/search?q={}", encode_query(s)));
    }
    Some(format!("https://{s}"))
}

fn encode_query(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// "Kata" = run alfanumerik; pemisah URL (`/ . - ? & = : #`) dilewati dulu,
/// baru run kata — Ctrl+← dari awal kata langsung ke kata sebelumnya.
fn word_left(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut i = cursor.min(chars.len());
    while i > 0 && !chars[i - 1].is_alphanumeric() {
        i -= 1;
    }
    while i > 0 && chars[i - 1].is_alphanumeric() {
        i -= 1;
    }
    i
}

fn word_right(text: &str, cursor: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut i = cursor.min(chars.len());
    while i < chars.len() && !chars[i].is_alphanumeric() {
        i += 1;
    }
    while i < chars.len() && chars[i].is_alphanumeric() {
        i += 1;
    }
    i
}

/// Rentang kata alfanumerik pada karakter `idx` (double-click); pemisah -> kosong.
fn word_range_at(text: &str, idx: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let mut start = idx.min(chars.len() - 1);
    if !chars[start].is_alphanumeric() {
        return (start, start);
    }
    while start > 0 && chars[start - 1].is_alphanumeric() {
        start -= 1;
    }
    let mut end = start;
    while end < chars.len() && chars[end].is_alphanumeric() {
        end += 1;
    }
    (start, end)
}

/// Indeks aktif setelah tab `closing` dihapus dari daftar yang tersisa
/// `len_after` tab. Tab di kiri aktif menggeser aktif ke kiri; menutup
/// aktif memilih tab di posisinya (atau terakhir bila yang ditutup terakhir).
fn active_after_close(active: usize, closing: usize, len_after: usize) -> usize {
    if len_after == 0 {
        return 0;
    }
    if closing < active {
        active - 1
    } else if closing == active {
        closing.min(len_after - 1)
    } else {
        active
    }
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
    if msg == WM_SHOW_MENU {
        show_menu(hwnd);
        return LRESULT(0);
    }
    let user = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    if user != 0 {
        let win = &mut *(user as *mut Window);
        if let Some(result) = win.on_message(hwnd, msg, wp, lp) {
            return result;
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Menu memompa pesan sendiri, jadi `Window` hanya dipinjam sebelum dan
/// sesudahnya; pointer dibaca ulang karena jendela bisa sudah hilang (I5).
unsafe fn show_menu(hwnd: HWND) {
    let window = || (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Window).as_mut();
    let Some(anchor) = window().map(Window::open_menu) else { return };
    let command = AppMenu::show(hwnd, anchor);
    if let Some(win) = window() {
        win.run_menu(command);
    }
}

#[cfg(test)]
mod tests {
    use super::{active_after_close, greeting_for_hour, ntp_html, to_url, word_left, word_range_at, word_right, HOME_URL, navigate_url};

    #[test]
    fn active_after_close_keeps_focus_sane() {
        assert_eq!(active_after_close(2, 0, 2), 1); // menutup di kiri aktif
        assert_eq!(active_after_close(2, 2, 2), 1); // menutup aktif terakhir
        assert_eq!(active_after_close(1, 1, 3), 1); // menutup aktif tengah
        assert_eq!(active_after_close(0, 1, 2), 0); // menutup di kanan aktif
        assert_eq!(active_after_close(0, 0, 0), 0);
    }

    #[test]
    fn word_nav_skips_separators_then_word() {
        let s = "https://example.com/path";
        assert_eq!(word_left(s, s.chars().count()), 20); // awal "path"
        assert_eq!(word_left(s, 20), 8); // awal "example"
        assert_eq!(word_left(s, 8), 0); // awal "https"
        assert_eq!(word_right(s, 0), 5); // akhir "https"
        assert_eq!(word_right(s, 5), 15); // akhir "example"
        assert_eq!(word_right(s, 15), 19); // akhir "com"
        assert_eq!(word_right(s, 19), s.chars().count());
        assert_eq!(word_left("", 0), 0);
        assert_eq!(word_right(s, 99), s.chars().count());
    }

    #[test]
    fn word_range_selects_word_under_cursor() {
        let s = "https://example.com/path";
        assert_eq!(word_range_at(s, 10), (8, 15));
        assert_eq!(word_range_at(s, 8), (8, 15));
        assert_eq!(word_range_at(s, 15), (15, 15)); // pemisah '.'
        assert_eq!(word_range_at(s, 99), (20, s.chars().count())); // kata terakhir
    }

    #[test]
    fn greeting_boundaries() {
        assert_eq!(greeting_for_hour(0), "Selamat malam");
        assert_eq!(greeting_for_hour(4), "Selamat malam");
        assert_eq!(greeting_for_hour(5), "Selamat pagi");
        assert_eq!(greeting_for_hour(10), "Selamat pagi");
        assert_eq!(greeting_for_hour(11), "Selamat siang");
        assert_eq!(greeting_for_hour(15), "Selamat siang");
        assert_eq!(greeting_for_hour(16), "Selamat sore");
        assert_eq!(greeting_for_hour(18), "Selamat sore");
        assert_eq!(greeting_for_hour(19), "Selamat malam");
    }

    #[test]
    fn ntp_html_has_clock_and_live_script() {
        let html = ntp_html();
        assert!(html.contains("id=\"clock\""));
        assert!(html.contains("setInterval(tick,5000)"));
        assert!(!html.contains("__CLOCK__"));
        assert!(!html.contains("__DATE__"));
    }

    #[test]
    fn searches_when_input_is_not_a_domain() {
        assert_eq!(
            to_url("halo dunia").as_deref(),
            Some("https://www.bing.com/search?q=halo%20dunia")
        );
        assert_eq!(
            to_url("brave").as_deref(),
            Some("https://www.bing.com/search?q=brave")
        );
    }

    #[test]
    fn ntp_maps_to_encoded_data_url() {
        assert_eq!(navigate_url("https://example.test"), "https://example.test");
        let data = navigate_url(HOME_URL);
        assert!(data.starts_with("data:text/html;charset=utf-8,"));
        assert!(!data.contains('<'));
        assert!(data.contains("%3Ctitle%3ENew%20Tab"));
    }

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
