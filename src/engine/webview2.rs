//! WebView2 engine (Evergreen, ADR 0001). Semua COM hidup di sini (I4).
//! Callback tidak pernah menyentuh state aplikasi: semuanya mendorong `Ev`
//! ke antrean mesin, yang dipanen `Window` pemegangnya di loop pesan
//! (ADR 0008). Pointer mentah `this` aman karena: satu thread STA, mesin
//! stabil di heap (field dari `Window` yang di-`Box::into_raw`), dan
//! `View::drop` → `ctl.Close()` melepas handler sebelum antrean mati.

use super::mesin::{Ev, Mesin, MesinError, ViewHost, ViewId};
use std::collections::HashMap;
use std::path::Path;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR, BOOL};
use windows::Win32::Foundation::{E_POINTER, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU};

type Res<T> = windows::core::Result<T>;

fn read(f: impl FnOnce(*mut PWSTR) -> Res<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_ok() {
        take_pwstr(p)
    } else {
        String::new()
    }
}

fn flag(f: impl FnOnce(*mut BOOL) -> Res<()>) -> bool {
    let mut b = BOOL(0);
    f(&mut b).is_ok() && b.as_bool()
}

pub struct WebView2Mesin {
    // views DULU: kontroler harus tertutup (handler dilepas) sebelum env mati.
    views: HashMap<ViewId, View>,
    env: Option<ICoreWebView2Environment>,
    events: Vec<Ev>,
    starting: bool,
}

impl WebView2Mesin {
    pub fn new() -> Self {
        Self {
            views: HashMap::new(),
            env: None,
            events: Vec::new(),
            starting: false,
        }
    }
}

impl Mesin for WebView2Mesin {
    fn start(&mut self, user_data_dir: &Path) -> std::result::Result<(), MesinError> {
        if self.env.is_some() || self.starting {
            return Ok(());
        }
        self.starting = true;
        let this = self as *mut WebView2Mesin;
        let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |hr, env| {
                let e = unsafe { &mut *this };
                e.starting = false;
                match hr.and_then(|_| env.ok_or_else(|| E_POINTER.into())) {
                    Ok(env) => {
                        e.env = Some(env);
                        e.events.push(Ev::EnvReady(Ok(())));
                    }
                    Err(err) => e.events.push(Ev::EnvReady(Err(format!("{err:?}")))),
                }
                Ok(())
            },
        ));
        let opts = CoreWebView2EnvironmentOptions::default();
        let opts: ICoreWebView2EnvironmentOptions = opts.into();
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(user_data_dir),
                &opts,
                &done,
            )
            .map_err(|e| MesinError::Com(format!("{e:?}")))?;
        }
        Ok(())
    }

    fn take_events(&mut self) -> Vec<Ev> {
        std::mem::take(&mut self.events)
    }

    fn new_view(&mut self, id: ViewId, host: &ViewHost) -> std::result::Result<(), MesinError> {
        // Clone antarmuka COM (AddRef) supaya borrow immutable selesai sebelum
        // `self as *mut` di bawah.
        let env = self.env.clone().ok_or(MesinError::NotReady)?;
        let this = self as *mut WebView2Mesin;
        let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |hr, ctl| {
                let e = unsafe { &mut *this };
                match hr.and_then(|_| ctl.ok_or_else(|| E_POINTER.into())) {
                    Ok(ctl) => {
                        match View::make(this, ctl, id) {
                            Ok(v) => {
                                e.views.insert(id, v);
                                e.events.push(Ev::ViewReady(id, Ok(())));
                            }
                            Err(err) => {
                                e.events.push(Ev::ViewReady(id, Err(format!("{err:?}"))));
                            }
                        }
                    }
                    Err(err) => e.events.push(Ev::ViewReady(id, Err(format!("{err:?}")))),
                }
                Ok(())
            },
        ));
        unsafe { env.CreateCoreWebView2Controller(host.hwnd, &done) }
            .map_err(|e| MesinError::Com(format!("{e:?}")))?;
        Ok(())
    }

    // Panggilan WebView2 (Navigate/SetBounds/MoveFocus/TrySuspend) dapat
    // mem-pump pesan STA: handler COM kita fire sinkron di dalamnya dan
    // membuat `&mut WebView2Mesin` lewat `this`. Maka borrow `self.views`
    // HARUS selesai sebelum panggilan: dua borrow tumpang tindih = aliasing
    // tak tertdefinisi yang di rilis (LTO) termanifestasi AV di dreamy.exe
    // (WER 0xc0000005). Antarmuka di-clone keluar (AddRef) dulu.

    fn go(&self, id: ViewId, url: &str) {
        let Some(web) = self.views.get(&id).map(|v| v.web.clone()) else {
            return;
        };
        let _ = unsafe { web.Navigate(&HSTRING::from(url)) };
    }

    fn back(&self, id: ViewId) {
        let Some(web) = self.views.get(&id).map(|v| v.web.clone()) else {
            return;
        };
        let _ = unsafe { web.GoBack() };
    }

    fn forward(&self, id: ViewId) {
        let Some(web) = self.views.get(&id).map(|v| v.web.clone()) else {
            return;
        };
        let _ = unsafe { web.GoForward() };
    }

    fn set_bounds(&self, id: ViewId, r: RECT) {
        let Some(ctl) = self.views.get(&id).map(|v| v.ctl.clone()) else {
            return;
        };
        let _ = unsafe { ctl.SetBounds(r) };
    }

    fn set_visible(&self, id: ViewId, visible: bool) {
        let Some(ctl) = self.views.get(&id).map(|v| v.ctl.clone()) else {
            return;
        };
        let _ = unsafe { ctl.SetIsVisible(visible) };
    }

    fn focus(&self, id: ViewId) {
        let Some(ctl) = self.views.get(&id).map(|v| v.ctl.clone()) else {
            return;
        };
        let _ = unsafe { ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    }

    fn suspend(&mut self, id: ViewId) {
        let Some(web) = self.views.get(&id).map(|v| v.web.clone()) else {
            return;
        };
        if let Ok(w) = web.cast::<ICoreWebView2_3>() {
            let h = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
            let _ = unsafe { w.TrySuspend(&h) };
        }
    }

    fn discard(&mut self, id: ViewId) {
        // Drop View menutup kontroler; navigasi berikutnya membuat renderer baru.
        self.views.remove(&id);
    }

    fn flush(&mut self) {
        // WebView2 memersisten cookies/sesi sendiri; tidak ada yang perlu ditulis.
    }
}

/// Satu view yang hidup: kontroler + halaman. Drop menutup kontroler.
struct View {
    ctl: ICoreWebView2Controller,
    web: ICoreWebView2,
}

impl Drop for View {
    fn drop(&mut self) {
        let _ = unsafe { self.ctl.Close() };
    }
}

impl View {
    /// Buat view + pasang hook event (set M1, ADR 0008). Semua callback
    /// mendorong `Ev` ke antrean mesin lewat `this`.
    fn make(this: *mut WebView2Mesin, ctl: ICoreWebView2Controller, id: ViewId) -> Res<Self> {
        let web = unsafe { ctl.CoreWebView2()? };
        let v = Self {
            ctl: ctl.clone(),
            web: web.clone(),
        };
        let mut t = 0i64;
        let t = &mut t;
        unsafe {
            web.add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |w, _| {
                    if let Some(w) = w {
                        let e = &mut *this;
                        e.events.push(Ev::Title(id, read(|p| w.DocumentTitle(p))));
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |w, a| {
                    if let (Some(w), Some(a)) = (w, a) {
                        let e = &mut *this;
                        let src = read(|p| w.Source(p));
                        let new_doc = flag(|p| a.IsNewDocument(p));
                        e.events.push(Ev::Source(id, src, new_doc));
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, _| {
                    let e = &mut *this;
                    e.events.push(Ev::Loading(id));
                    Ok(())
                })),
                t,
            )?;
            web.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, a| {
                    let e = &mut *this;
                    let ok = a.is_some_and(|a| flag(|p| a.IsSuccess(p)));
                    e.events.push(Ev::Loaded(id, ok));
                    Ok(())
                })),
                t,
            )?;
            web.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |w, _| {
                    if let Some(w) = w {
                        let e = &mut *this;
                        let back = flag(|p| w.CanGoBack(p));
                        let fwd = flag(|p| w.CanGoForward(p));
                        e.events.push(Ev::Nav(id, back, fwd));
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, a| {
                    let Some(a) = a else {
                        return Ok(());
                    };
                    let user = flag(|p| a.IsUserInitiated(p));
                    let _ = a.SetHandled(true);
                    if user {
                        let e = &mut *this;
                        e.events.push(Ev::NewWindow(id, read(|p| a.Uri(p))));
                    }
                    Ok(())
                })),
                t,
            )?;
            web.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, a| {
                    let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    if let Some(a) = a {
                        a.ProcessFailedKind(&mut k)?;
                        if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                            let e = &mut *this;
                            e.events.push(Ev::Crash(id));
                        }
                    }
                    Ok(())
                })),
                t,
            )?;
            // Ctrl+L / Alt+D / F6: halaman tidak pernah sampai ke parent HWND,
            // jadi shortcut omnibox Brave harus dicegat di sini (ADR 0011).
            // webview2-com 0.39: event ini milik ICoreWebView2Controller (bukan
            // _2/_3), dan args tidak punya KeyEventState — modifier dibaca via
            // GetKeyState, jenis tekan via KeyEventKind.
            let _ = v.ctl.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()); };
                    let mut vk = 0u32;
                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND(0);
                    let _ = args.VirtualKey(&mut vk);
                    let _ = args.KeyEventKind(&mut kind);
                    if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                    {
                        return Ok(());
                    }
                    let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                    let alt = GetKeyState(VK_MENU.0 as i32) < 0;
                    // VK_L = 0x4C, VK_D = 0x44, VK_F6 = 0x75.
                    let focus = (ctrl && vk == 0x4C) || (alt && vk == 0x44) || vk == 0x75;
                    if focus {
                        let _ = args.SetHandled(true);
                        let e = &mut *this;
                        e.events.push(Ev::FocusBar(id));
                    }
                    Ok(())
                })),
                t,
            );
        }
        v.paper();
        Ok(v)
    }

    /// Warna di balik halaman yang belum tergambar: wave-blue shell (CLEAR).
    fn paper(&self) {
        if let Ok(c) = self.ctl.cast::<ICoreWebView2Controller2>() {
            let v = COREWEBVIEW2_COLOR {
                A: 255,
                R: 0x0D,
                G: 0x26,
                B: 0x45,
            };
            let _ = unsafe { c.SetDefaultBackgroundColor(v) };
        }
    }
}
