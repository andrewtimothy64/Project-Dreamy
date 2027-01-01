pub mod renderer;
pub mod elements;
pub mod layout;
pub mod font;

use font::FontRaster;
use layout::Layout;

/// Strip atas milik shell, px logis @96 dpi (selaras SHELL_TOP di window.rs):
/// baris tab (38) + toolbar (56), layout dua baris ala Brave/Madify.
const SHELL_TOP_LOGIS: i32 = 94;
const TAB_H: f32 = 38.0;

const BTN: f32 = 36.0;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const URL_H: f32 = 36.0;
const TAB_W: f32 = 240.0;
/// Tombol caption (min/max/close) gaya Madify: lebar tetap, tinggi = baris tab,
/// menempel di tepi kanan tanpa padding, datar (warna tab bar, glyph saja).
const CAP_W: f32 = 46.0;

// Palet dark ala Brave: tab bar paling gelap, tab aktif menonjol ke toolbar,
// address bar pill lebih terang dari toolbar.
const C_TABBAR: [f32; 4] = [0.11, 0.11, 0.13, 1.0];
const C_TAB: [f32; 4] = [0.20, 0.20, 0.23, 1.0];
const C_TAB_INACTIVE: [f32; 4] = [0.13, 0.13, 0.15, 1.0];
const C_TOOLBAR: [f32; 4] = [0.16, 0.16, 0.19, 1.0];
const C_URL: [f32; 4] = [0.24, 0.24, 0.28, 1.0];
// Biru hanya saat select-all; focus biasa tetap warna pill normal, cukup kursor.
const C_URL_SELECTED: [f32; 4] = [0.16, 0.45, 0.90, 1.0];

const T_GLYPH_ON: [f32; 4] = [0.92, 0.92, 0.94, 1.0];
const T_GLYPH_OFF: [f32; 4] = [0.5, 0.5, 0.53, 1.0];
const T_URL: [f32; 4] = [0.88, 0.88, 0.9, 1.0];

/// Region toolbar yang bisa diklik Window (koordinat px client).
#[derive(Clone, Copy, PartialEq)]
pub enum ShellHit {
    Back,
    Forward,
    Reload,
    Menu,
    UrlBar,
    Tab(usize),
    TabClose(usize),
    NewTab,
    Minimize,
    Maximize,
    Close,
}

pub struct Shell {
    renderer: renderer::Renderer,
    font: FontRaster,
    width: u32,
    height: u32,
    strip: i32,
    back_on: bool,
    fwd_on: bool,
    editing: bool,
    selected: bool,
    maximized: bool,
    loading: bool,
    back: elements::Rect,
    forward: elements::Rect,
    reload: elements::Rect,
    menu: elements::Rect,
    url: elements::Rect,
    minimize: elements::Rect,
    maximize: elements::Rect,
    close: elements::Rect,
    tab_count: usize,
    active_tab: usize,
    pinned_flags: Vec<bool>,
    tabs: Vec<elements::Rect>,
    tab_close: Option<(usize, elements::Rect)>,
    new_tab: elements::Rect,
}

impl Shell {
    pub fn new(
        device: std::sync::Arc<wgpu::Device>,
        queue: std::sync::Arc<wgpu::Queue>,
        format: wgpu::TextureFormat,
    ) -> Self {
        let renderer = renderer::Renderer::new(device.clone(), queue.clone(), format);
        let font = FontRaster::new(
            device,
            queue,
            renderer.text_sampler(),
            renderer.text_bind_group_layout(),
        );
        let blank = |color: [f32; 4]| elements::Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0, color, radius: 0.0 };
        Self {
            renderer,
            font,
            width: 0,
            height: 0,
            strip: 0,
            back_on: false,
            fwd_on: false,
            editing: false,
            selected: false,
            maximized: false,
            loading: false,
            back: blank(C_TOOLBAR),
            forward: blank(C_TOOLBAR),
            reload: blank(C_TOOLBAR),
            menu: blank(C_TOOLBAR),
            url: blank(C_URL),
            minimize: blank(C_TABBAR),
            maximize: blank(C_TABBAR),
            close: blank(C_TABBAR),
            tab_count: 0,
            active_tab: 0,
            pinned_flags: Vec::new(),
            tabs: Vec::new(),
            tab_close: None,
            new_tab: blank(C_TABBAR),
        }
    }

    pub fn set_size(&mut self, width: u32, height: u32, dpi: u32) {
        // DPI bisa berubah tanpa resize fisik (pindah monitor): strip harus
        // ikut, jadi cek `strip` juga, bukan hanya w/h.
        let strip = (dpi.max(96) as i32) * SHELL_TOP_LOGIS / 96;
        if width == self.width && height == self.height && strip == self.strip {
            return;
        }
        self.width = width;
        self.height = height;
        self.strip = strip;
        self.relayout();
    }

    pub fn set_enabled(&mut self, back: bool, forward: bool) {
        if back == self.back_on && forward == self.fwd_on {
            return;
        }
        self.back_on = back;
        self.fwd_on = forward;
        self.relayout();
    }

    pub fn set_editing(&mut self, editing: bool) {
        if editing == self.editing {
            return;
        }
        self.editing = editing;
        self.relayout();
    }

    pub fn is_editing(&self) -> bool {
        self.editing
    }

    /// Select-all di address bar: pill lebih terang dari focus biasa.
    pub fn set_selected(&mut self, selected: bool) {
        if selected == self.selected {
            return;
        }
        self.selected = selected;
        self.relayout();
    }

    pub fn is_maximized(&self) -> bool {
        self.maximized
    }

    /// Indikator loading tab aktif: bar biru tipis di tepi bawah strip.
    /// `Ev` tidak membawa persen, jadi indeterminate (on/off saja).
    pub fn set_loading(&mut self, loading: bool) {
        if loading == self.loading {
            return;
        }
        self.loading = loading;
        self.relayout();
    }

    /// Glyph maximize/restore digambar ulang dari flag ini; quad caption
    /// tidak berubah, jadi tidak perlu relayout.
    pub fn set_maximized(&mut self, maximized: bool) {
        self.maximized = maximized;
    }

    /// Sudut kanan-bawah tombol menu (px client): jangkar popup menu.
    pub fn menu_anchor(&self) -> (i32, i32) {
        ((self.menu.x + self.menu.w) as i32, (self.menu.y + self.menu.h) as i32)
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<ShellHit> {
        if y < 0.0 || y >= self.strip as f32 {
            return None;
        }
        if let Some((i, r)) = self.tab_close {
            if self.contains(&r, x, y) {
                return Some(ShellHit::TabClose(i));
            }
        }
        for (i, r) in self.tabs.iter().enumerate() {
            if self.contains(r, x, y) {
                return Some(ShellHit::Tab(i));
            }
        }
        if self.contains(&self.new_tab, x, y) {
            return Some(ShellHit::NewTab);
        }
        if self.contains(&self.minimize, x, y) {
            return Some(ShellHit::Minimize);
        }
        if self.contains(&self.maximize, x, y) {
            return Some(ShellHit::Maximize);
        }
        if self.contains(&self.close, x, y) {
            return Some(ShellHit::Close);
        }
        if self.contains(&self.url, x, y) {
            return Some(ShellHit::UrlBar);
        }
        if self.contains(&self.back, x, y) {
            return Some(ShellHit::Back);
        }
        if self.contains(&self.forward, x, y) {
            return Some(ShellHit::Forward);
        }
        if self.contains(&self.reload, x, y) {
            return Some(ShellHit::Reload);
        }
        if self.contains(&self.menu, x, y) {
            return Some(ShellHit::Menu);
        }
        None
    }

    /// Indeks karakter (bukan byte) pada posisi klik `x` (px client) di pill
    /// URL — invers `draw_url_text`: geometri/advance yang sama persis.
    pub fn url_char_at(&mut self, x: f32, text: &str) -> usize {
        let count = text.chars().count();
        if count == 0 || self.url.w <= 0.0 {
            return 0;
        }
        let height = (self.url.h * 0.45).max(8.0) as u32;
        let Some(full) = self.font.glyph(text, height) else {
            return count;
        };
        let tw = full.width as f32;
        let base_x = (self.url.x + 10.0).min((self.url.x + self.url.w - tw).max(self.url.x));
        if x <= base_x + 1.0 {
            return 0;
        }
        let mut prev = base_x + 1.0;
        for i in 1..=count {
            let end = self.advance_x(text, i, height, base_x, tw);
            if x < (prev + end) * 0.5 {
                return i - 1;
            }
            prev = end;
        }
        count
    }

    /// `tabs` = (judul, aktif, pinned) per tab, urutan strip. Jumlah/aktif/
    /// pinned yang berubah memicu relayout sebelum quad dasar digambar.
    pub fn draw(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        url_text: &str,
        tabs: &[(String, bool, bool)],
        url_edit: Option<(bool, usize, usize)>,
    ) {
        let active = tabs.iter().position(|(_, a, _)| *a).unwrap_or(0);
        let pinned: Vec<bool> = tabs.iter().map(|(_, _, p)| *p).collect();
        if self.tab_count != tabs.len() || self.active_tab != active || self.pinned_flags != pinned {
            self.tab_count = tabs.len();
            self.active_tab = active;
            self.pinned_flags = pinned;
            self.relayout();
        }
        self.renderer.draw(pass);
        if self.width == 0 || self.height == 0 {
            return;
        }
        let layout = Layout::new(self.width as f32, self.height as f32);
        let (back, forward, reload, menu, back_on, fwd_on, maximized) = (
            self.back,
            self.forward,
            self.reload,
            self.menu,
            self.back_on,
            self.fwd_on,
            self.maximized,
        );
        let (minimize, maximize, close) = (self.minimize, self.maximize, self.close);
        self.draw_label(pass, &layout, "\u{2190}", back, back_on);
        self.draw_label(pass, &layout, "\u{2192}", forward, fwd_on);
        self.draw_label(pass, &layout, "\u{21bb}", reload, true);
        self.draw_label(pass, &layout, "\u{2261}", menu, true);
        self.draw_label(pass, &layout, "\u{2500}", minimize, true);
        self.draw_label(
            pass,
            &layout,
            if maximized { "\u{2750}" } else { "\u{25a1}" },
            maximize,
            true,
        );
        self.draw_label(pass, &layout, "\u{2715}", close, true);
        if let Some((_, r)) = self.tab_close {
            self.draw_label(pass, &layout, "\u{2715}", r, true);
        }
        self.draw_label(pass, &layout, "+", self.new_tab, true);
        // Indeks-based: `Rect` adalah Copy, jadi ambil salinannya dulu agar
        // `self.tabs` tidak meminjam `self` saat draw_tab_text butuh `&mut self`.
        for i in 0..self.tabs.len() {
            let r = self.tabs[i];
            // Tab pinned sempit: cukup quad-nya, judul/favicon menyusul.
            if let Some((title, active, pinned)) = tabs.get(i) {
                if !pinned {
                    self.draw_tab_text(pass, &layout, title, r, *active);
                }
            }
        }
        self.draw_url_text(pass, &layout, url_text, url_edit);
    }

    fn draw_label(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        layout: &Layout,
        glyph: &str,
        r: elements::Rect,
        on: bool,
    ) {
        let height = (r.h * 0.5).max(8.0) as u32;
        let Some(tex) = self.font.glyph(glyph, height) else {
            return;
        };
        let (tw, th) = (tex.width as f32, tex.height as f32);
        let x = r.x + (r.w - tw) / 2.0;
        let y = r.y + (r.h - th) / 2.0;
        let tint = if on { T_GLYPH_ON } else { T_GLYPH_OFF };
        let verts =
            elements::Rect { x, y, w: tw, h: th, color: tint, radius: 0.0 }.to_clip_text_vertices(layout, tint);
        self.renderer.draw_text(pass, &tex.view, &tex.bind_group, &verts);
    }

    /// Judul satu tab di baris tab. Judul yang tidak muat diganti "…"
    /// (pipeline teks tanpa scissor/clipping, overflow akan menembus tab).
    fn draw_tab_text(&mut self, pass: &mut wgpu::RenderPass<'_>, layout: &Layout, title: &str, r: elements::Rect, active: bool) {
        if title.is_empty() || r.w <= 0.0 {
            return;
        }
        let height = (r.h * 0.45).max(8.0) as u32;
        // Ruang kanan tab aktif dicadangkan untuk tombol ×.
        let avail = (r.w - if active { 30.0 } else { 12.0 }).max(8.0);
        let text = match self.font.glyph(title, height) {
            Some(tex) if tex.width as f32 <= avail => title,
            _ => "\u{2026}",
        };
        let Some(tex) = self.font.glyph(text, height) else { return };
        let (tw, th) = (tex.width as f32, tex.height as f32);
        let x = r.x + 12.0;
        let y = r.y + (r.h - th) / 2.0;
        let verts = elements::Rect { x, y, w: tw, h: th, color: T_URL, radius: 0.0 }
            .to_clip_text_vertices(layout, T_URL);
        self.renderer.draw_text(pass, &tex.view, &tex.bind_group, &verts);
    }

    fn draw_url_text(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        layout: &Layout,
        text: &str,
        url_edit: Option<(bool, usize, usize)>,
    ) {
        let pad = 10.0;
        if text.is_empty() {
            if url_edit.is_some() {
                // Ujung advance teks yang belum ada: ink akan mulai di x+1 (padding tekstur).
                self.draw_caret(pass, layout, self.url.x + pad + 1.0);
            }
            return;
        }
        let height = (self.url.h * 0.45).max(8.0) as u32;
        let Some(tex) = self.font.glyph(text, height) else {
            return;
        };
        let (tw, th) = (tex.width as f32, tex.height as f32);
        let x = (self.url.x + pad).min((self.url.x + self.url.w - tw).max(self.url.x));
        let y = self.url.y + (self.url.h - th) / 2.0;
        // Select-all: teks putih penuh (pill juga lebih terang, lihat relayout).
        let tint = if url_edit.is_some_and(|(selected, _, _)| selected) {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            T_URL
        };
        // Seleksi sebagian: teks terpilih diinvert (hitam di atas blok biru),
        // teks lain putih; blok biru digambar dulu, lalu tiga potong teks.
        if let Some((true, sel_end, sel_start)) = url_edit {
            if sel_start < sel_end {
                let ax = self.advance_x(text, sel_start, height, x, tw);
                let bx = self.advance_x(text, sel_end, height, x, tw);
                let sel_rect = elements::Rect {
                    x: ax,
                    y: self.url.y + 4.0,
                    w: (bx - ax).max(1.0),
                    h: self.url.h - 8.0,
                    color: C_URL_SELECTED,
                    radius: 0.0,
                };
                let quad = elements::Rect { ..sel_rect };
                let verts = quad.to_clip_vertices(layout);
                let _ = verts;
                self.draw_selection_block(pass, layout, sel_rect);
                let before: String = text.chars().take(sel_start).collect();
                let mid: String = text.chars().skip(sel_start).take(sel_end - sel_start).collect();
                let after: String = text.chars().skip(sel_end).collect();
                self.draw_url_piece(pass, layout, &before, x, y, height);
                let mid_x = self.advance_x(text, sel_start, height, x, tw) - 1.0;
                if let Some(mtex) = self.font.glyph(&mid, height) {
                    let mw = mtex.width as f32;
                    let mv = elements::Rect { x: mid_x, y, w: mw, h: th, color: [0.0, 0.0, 0.0, 1.0], radius: 0.0 }
                        .to_clip_text_vertices(layout, [0.0, 0.0, 0.0, 1.0]);
                    self.renderer.draw_text(pass, &mtex.view, &mtex.bind_group, &mv);
                }
                let after_x = self.advance_x(text, sel_end, height, x, tw) - 1.0;
                self.draw_url_piece(pass, layout, &after, after_x, y, height);
                return;
            }
        }
        let verts = elements::Rect { x, y, w: tw, h: th, color: tint, radius: 0.0 }
            .to_clip_text_vertices(layout, tint);
        self.renderer.draw_text(pass, &tex.view, &tex.bind_group, &verts);
        if let Some((selected, cursor, _)) = url_edit {
            if !selected {
                // Tekstur glyph punya padding 1px kiri/kanan (lihat font.rs).
                let caret_x = self.advance_x(text, cursor, height, x, tw);
                self.draw_caret(pass, layout, caret_x.min(self.url.x + self.url.w - 2.0));
            }
        }
    }

    fn draw_selection_block(&mut self, pass: &mut wgpu::RenderPass<'_>, layout: &Layout, r: elements::Rect) {
        // Blok seleksi butuh pipeline quad; renderer hanya punya satu vertex
        // buffer untuk shell, jadi gambar lewat helper renderer yang ada.
        self.renderer.draw_rect(pass, &r, layout);
    }

    fn draw_url_piece(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        layout: &Layout,
        piece: &str,
        x: f32,
        y: f32,
        height: u32,
    ) {
        if piece.is_empty() {
            return;
        }
        let Some(tex) = self.font.glyph(piece, height) else { return };
        let (tw, th) = (tex.width as f32, tex.height as f32);
        let verts = elements::Rect { x, y, w: tw, h: th, color: T_URL, radius: 0.0 }
            .to_clip_text_vertices(layout, T_URL);
        self.renderer.draw_text(pass, &tex.view, &tex.bind_group, &verts);
    }

    /// Posisi x ujung advance dari `cursor` karakter pertama himpunan
    /// (digambar mulai `x`, lebar tekstur penuh `tw`). Dipakai kursor & seleksi.
    fn advance_x(&mut self, text: &str, cursor: usize, height: u32, x: f32, tw: f32) -> f32 {
        let prefix: String = text.chars().take(cursor).collect();
        if prefix.is_empty() {
            return x + 1.0;
        }
        self.font
            .glyph(&prefix, height)
            .map(|t| x + 1.0 + (t.width as f32 - 2.0).max(0.0))
            .unwrap_or(x + tw)
    }

    /// Gambar `|` dengan ink-nya ditengahkan pada `advance_end`, supaya
    /// tidak melayang di kanan teks karena side-bearing glyph.
    fn draw_caret(&mut self, pass: &mut wgpu::RenderPass<'_>, layout: &Layout, advance_end: f32) {
        let height = (self.url.h * 0.55).max(8.0) as u32;
        let Some(tex) = self.font.glyph("|", height) else {
            return;
        };
        let (tw, th) = (tex.width as f32, tex.height as f32);
        let x = advance_end - tw * 0.5;
        let y = self.url.y + (self.url.h - th) / 2.0;
        let tint = [1.0, 1.0, 1.0, 1.0];
        let verts = elements::Rect { x, y, w: tw, h: th, color: tint, radius: 0.0 }
            .to_clip_text_vertices(layout, tint);
        self.renderer.draw_text(pass, &tex.view, &tex.bind_group, &verts);
    }

    fn contains(&self, r: &elements::Rect, x: f32, y: f32) -> bool {
        r.w > 0.0 && x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
    }

    fn relayout(&mut self) {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 {
            return;
        }
        let layout = Layout::new(w as f32, h as f32);
        let wf = w as f32;
        let s = self.strip as f32;
        // Baris 1: tab aktif + caption. Baris 2: navigasi datar + pill URL.
        // Caption tinggal di baris tab (ala Brave), bukan toolbar.
        // TAB_H logis, diskalakan proporsional terhadap strip fisik (DPI).
        let tab_h = s * TAB_H / SHELL_TOP_LOGIS as f32;
        let tabbar = elements::Rect { x: 0.0, y: 0.0, w: wf, h: tab_h, color: C_TABBAR, radius: 0.0 };
        // Strip tab: pinned tetap 40px di kiri; tab biasa menyusut rata bila
        // caption + tombol + tidak cukup untuk TAB_W penuh. Tombol × hanya
        // di tab aktif yang tidak pinned.
        let n = self.tab_count.max(1);
        let pinned_count = self.pinned_flags.iter().filter(|p| **p).count();
        let unpinned = (self.tab_count - pinned_count).max(1);
        let avail = (wf - 3.0 * CAP_W - 8.0 - 32.0).max(0.0);
        let gaps = ((n - 1) as f32) * 4.0;
        let tw = TAB_W.min(
            (avail - gaps - pinned_count as f32 * 40.0).max(0.0) / unpinned as f32,
        );
        let mut x = 8.0;
        self.tabs = (0..self.tab_count)
            .map(|i| {
                let w = if self.pinned_flags.get(i).copied().unwrap_or(false) { 40.0 } else { tw };
                let r = elements::Rect {
                    x,
                    y: 6.0,
                    w,
                    h: tab_h - 6.0,
                    color: if i == self.active_tab { C_TAB } else { C_TAB_INACTIVE },
                    radius: 8.0,
                };
                x += w + 4.0;
                r
            })
            .collect();
        self.tab_close = if self.pinned_flags.get(self.active_tab).copied().unwrap_or(false) {
            None
        } else {
            self.tabs.get(self.active_tab).copied().map(|r| {
                (
                    self.active_tab,
                    elements::Rect {
                        x: r.x + r.w - 20.0,
                        y: r.y + (r.h - 16.0) / 2.0,
                        w: 16.0,
                        h: 16.0,
                        color: C_TAB,
                        radius: 0.0,
                    },
                )
            })
        };
        self.new_tab = elements::Rect {
            x: x - 4.0,
            y: 6.0,
            w: 32.0,
            h: tab_h - 6.0,
            color: C_TABBAR,
            radius: 0.0,
        };
        self.close = elements::Rect { x: wf - CAP_W, y: 0.0, w: CAP_W, h: tab_h, color: C_TABBAR, radius: 0.0 };
        self.maximize = elements::Rect { x: wf - 2.0 * CAP_W, y: 0.0, w: CAP_W, h: tab_h, color: C_TABBAR, radius: 0.0 };
        self.minimize = elements::Rect { x: wf - 3.0 * CAP_W, y: 0.0, w: CAP_W, h: tab_h, color: C_TABBAR, radius: 0.0 };
        let ty = tab_h;
        let th = (s - tab_h).max(0.0);
        let by = ty + (th - BTN) / 2.0;
        // Tombol navigasi hanya hit-region (glyph saja, tanpa quad kotak).
        self.back = elements::Rect { x: PAD, y: by, w: BTN, h: BTN, color: C_TOOLBAR, radius: 0.0 };
        self.forward = elements::Rect { x: PAD + BTN + GAP, y: by, w: BTN, h: BTN, color: C_TOOLBAR, radius: 0.0 };
        self.reload = elements::Rect { x: PAD + 2.0 * (BTN + GAP), y: by, w: BTN, h: BTN, color: C_TOOLBAR, radius: 0.0 };
        self.menu = elements::Rect { x: wf - PAD - BTN, y: by, w: BTN, h: BTN, color: C_TOOLBAR, radius: 0.0 };
        let url_x = PAD + 3.0 * (BTN + GAP);
        self.url = elements::Rect {
            x: url_x,
            y: ty + (th - URL_H) / 2.0,
            w: (self.menu.x - GAP - url_x).max(0.0),
            h: URL_H,
            color: C_URL,
            radius: URL_H * 0.5,
        };
        if self.selected {
            self.url.color = C_URL_SELECTED;
        }
        let toolbar = elements::Rect { x: 0.0, y: ty, w: wf, h: th, color: C_TOOLBAR, radius: 0.0 };
        let loading_bar = elements::Rect {
            x: 0.0,
            y: s - 3.0,
            w: wf,
            h: 3.0,
            color: C_URL_SELECTED,
            radius: 0.0,
        };
        let mut quads: Vec<&elements::Rect> = vec![&tabbar];
        quads.extend(self.tabs.iter());
        quads.push(&toolbar);
        quads.push(&self.url);
        if self.loading {
            quads.push(&loading_bar);
        }
        let mut verts = Vec::new();
        for q in &quads {
            verts.extend_from_slice(&q.to_clip_vertices(&layout));
        }
        self.renderer.update_vertices(&verts);
    }
}
