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
const C_TOOLBAR: [f32; 4] = [0.16, 0.16, 0.19, 1.0];
const C_URL: [f32; 4] = [0.24, 0.24, 0.28, 1.0];
const C_URL_FOCUS: [f32; 4] = [0.11, 0.36, 0.72, 1.0];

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
    maximized: bool,
    back: elements::Rect,
    forward: elements::Rect,
    reload: elements::Rect,
    menu: elements::Rect,
    url: elements::Rect,
    minimize: elements::Rect,
    maximize: elements::Rect,
    close: elements::Rect,
    tab: elements::Rect,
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
            maximized: false,
            back: blank(C_TOOLBAR),
            forward: blank(C_TOOLBAR),
            reload: blank(C_TOOLBAR),
            menu: blank(C_TOOLBAR),
            url: blank(C_URL),
            minimize: blank(C_TABBAR),
            maximize: blank(C_TABBAR),
            close: blank(C_TABBAR),
            tab: blank(C_TAB),
        }
    }

    pub fn set_size(&mut self, width: u32, height: u32, dpi: u32) {
        if width == self.width && height == self.height {
            return;
        }
        self.width = width;
        self.height = height;
        self.strip = (dpi.max(96) as i32) * SHELL_TOP_LOGIS / 96;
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

    pub fn is_maximized(&self) -> bool {
        self.maximized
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

    pub fn draw(&mut self, pass: &mut wgpu::RenderPass<'_>, url_text: &str, tab_title: &str) {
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
        self.draw_tab_text(pass, &layout, tab_title);
        self.draw_url_text(pass, &layout, url_text);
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

    /// Judul tab aktif di baris tab. Judul yang tidak muat diganti "…"
    /// (pipeline teks tanpa scissor/clipping, overflow akan menembus tab).
    fn draw_tab_text(&mut self, pass: &mut wgpu::RenderPass<'_>, layout: &Layout, title: &str) {
        if title.is_empty() || self.tab.w <= 0.0 {
            return;
        }
        let height = (self.tab.h * 0.45).max(8.0) as u32;
        let avail = (self.tab.w - 24.0).max(8.0);
        let text = match self.font.glyph(title, height) {
            Some(tex) if tex.width as f32 <= avail => title,
            _ => "\u{2026}",
        };
        let Some(tex) = self.font.glyph(text, height) else { return };
        let (tw, th) = (tex.width as f32, tex.height as f32);
        let x = self.tab.x + 12.0;
        let y = self.tab.y + (self.tab.h - th) / 2.0;
        let verts = elements::Rect { x, y, w: tw, h: th, color: T_URL, radius: 0.0 }
            .to_clip_text_vertices(layout, T_URL);
        self.renderer.draw_text(pass, &tex.view, &tex.bind_group, &verts);
    }

    fn draw_url_text(&mut self, pass: &mut wgpu::RenderPass<'_>, layout: &Layout, text: &str) {
        if text.is_empty() {
            return;
        }
        let height = (self.url.h * 0.45).max(8.0) as u32;
        let Some(tex) = self.font.glyph(text, height) else {
            return;
        };
        let (tw, th) = (tex.width as f32, tex.height as f32);
        let pad = 10.0;
        let x = (self.url.x + pad).min((self.url.x + self.url.w - tw).max(self.url.x));
        let y = self.url.y + (self.url.h - th) / 2.0;
        let verts = elements::Rect { x, y, w: tw, h: th, color: T_URL, radius: 0.0 }
            .to_clip_text_vertices(layout, T_URL);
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
        self.tab = elements::Rect {
            x: 8.0,
            y: 6.0,
            w: TAB_W.min((wf - 3.0 * CAP_W - 24.0).max(0.0)),
            h: tab_h - 6.0,
            color: C_TAB,
            radius: 8.0,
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
        if self.editing {
            self.url.color = C_URL_FOCUS;
        }
        let toolbar = elements::Rect { x: 0.0, y: ty, w: wf, h: th, color: C_TOOLBAR, radius: 0.0 };
        let quads: Vec<&elements::Rect> = vec![&tabbar, &self.tab, &toolbar, &self.url];
        let mut verts = Vec::new();
        for q in &quads {
            verts.extend_from_slice(&q.to_clip_vertices(&layout));
        }
        self.renderer.update_vertices(&verts);
    }
}
