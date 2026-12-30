pub mod renderer;
pub mod elements;
pub mod layout;
pub mod font;

use font::FontRaster;
use layout::Layout;

/// Strip atas milik shell, px logis @96 dpi (selaras SHELL_TOP di window.rs).
const SHELL_TOP_LOGIS: i32 = 56;

const BTN: f32 = 36.0;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const URL_H: f32 = 36.0;
const MENU_W: f32 = 220.0;
const MENU_ROW_H: f32 = 36.0;
/// Tombol caption (min/max/close) gaya Madify: lebar tetap, tinggi = strip,
/// menempel di tepi kanan tanpa padding, datar (warna toolbar, glyph saja).
const CAP_W: f32 = 46.0;

const C_TOOLBAR: [f32; 4] = [0.13, 0.13, 0.15, 1.0];
const C_BTN: [f32; 4] = [0.23, 0.23, 0.26, 1.0];
const C_BTN_OFF: [f32; 4] = [0.15, 0.15, 0.17, 1.0];
const C_URL: [f32; 4] = [0.22, 0.22, 0.26, 1.0];
const C_URL_FOCUS: [f32; 4] = [0.11, 0.36, 0.72, 1.0];
const C_MENU: [f32; 4] = [0.17, 0.17, 0.2, 1.0];

const T_GLYPH_ON: [f32; 4] = [0.92, 0.92, 0.94, 1.0];
const T_GLYPH_OFF: [f32; 4] = [0.5, 0.5, 0.53, 1.0];
const T_URL: [f32; 4] = [0.88, 0.88, 0.9, 1.0];
const T_MENU: [f32; 4] = [0.9, 0.9, 0.92, 1.0];

/// Region toolbar yang bisa diklik Window (koordinat px client).
#[derive(Clone, Copy, PartialEq)]
pub enum ShellHit {
    Back,
    Forward,
    Reload,
    Menu,
    MenuReload,
    MenuHome,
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
    menu_open: bool,
    maximized: bool,
    back: elements::Rect,
    forward: elements::Rect,
    reload: elements::Rect,
    menu: elements::Rect,
    url: elements::Rect,
    menu_panel: elements::Rect,
    menu_reload: elements::Rect,
    menu_home: elements::Rect,
    minimize: elements::Rect,
    maximize: elements::Rect,
    close: elements::Rect,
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
        let blank = |color: [f32; 4]| elements::Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0, color };
        Self {
            renderer,
            font,
            width: 0,
            height: 0,
            strip: 0,
            back_on: false,
            fwd_on: false,
            editing: false,
            menu_open: false,
            maximized: false,
            back: blank(C_BTN),
            forward: blank(C_BTN),
            reload: blank(C_BTN),
            menu: blank(C_BTN),
            url: blank(C_URL),
            menu_panel: blank(C_MENU),
            menu_reload: blank(C_MENU),
            menu_home: blank(C_MENU),
            minimize: blank(C_TOOLBAR),
            maximize: blank(C_TOOLBAR),
            close: blank(C_TOOLBAR),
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

    pub fn is_menu_open(&self) -> bool {
        self.menu_open
    }

    pub fn set_menu_open(&mut self, open: bool) {
        if open == self.menu_open {
            return;
        }
        self.menu_open = open;
        self.relayout();
    }

    pub fn toggle_menu(&mut self) {
        self.set_menu_open(!self.menu_open);
    }

    pub fn is_maximized(&self) -> bool {
        self.maximized
    }

    /// Glyph maximize/restore digambar ulang dari flag ini; quad caption
    /// tidak berubah, jadi tidak perlu relayout.
    pub fn set_maximized(&mut self, maximized: bool) {
        self.maximized = maximized;
    }

    /// Tinggi panel menu di bawah strip (px fisik). Window memakainya untuk
    /// mendorong bounds WebView2 ke bawah: child HWND WebView2 selalu
    /// melukis di atas permukaan wgpu, jadi panel yang digambar di atasnya
    /// tanpa menggeser view tidak akan pernah terlihat / bisa diklik.
    pub fn menu_drop_height(&self) -> i32 {
        if self.menu_open {
            ((self.menu_panel.y + self.menu_panel.h) - self.strip as f32).max(0.0) as i32
        } else {
            0
        }
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<ShellHit> {
        if self.menu_open {
            if self.contains(&self.menu_reload, x, y) {
                return Some(ShellHit::MenuReload);
            }
            if self.contains(&self.menu_home, x, y) {
                return Some(ShellHit::MenuHome);
            }
        }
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

    pub fn draw(&mut self, pass: &mut wgpu::RenderPass<'_>, url_text: &str) {
        self.renderer.draw(pass);
        if self.width == 0 || self.height == 0 {
            return;
        }
        let layout = Layout::new(self.width as f32, self.height as f32);
        let (back, forward, reload, menu, back_on, fwd_on, menu_open, maximized) = (
            self.back,
            self.forward,
            self.reload,
            self.menu,
            self.back_on,
            self.fwd_on,
            self.menu_open,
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
        self.draw_url_text(pass, &layout, url_text);
        if menu_open {
            self.draw_menu_text(pass, &layout);
        }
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
            elements::Rect { x, y, w: tw, h: th, color: tint }.to_clip_text_vertices(layout, tint);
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
        let verts = elements::Rect { x, y, w: tw, h: th, color: T_URL }
            .to_clip_text_vertices(layout, T_URL);
        self.renderer.draw_text(pass, &tex.view, &tex.bind_group, &verts);
    }

    fn draw_menu_text(&mut self, pass: &mut wgpu::RenderPass<'_>, layout: &Layout) {
        self.draw_text_left(pass, layout, "Muat ulang", self.menu_reload);
        self.draw_text_left(pass, layout, "Beranda", self.menu_home);
    }

    fn draw_text_left(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        layout: &Layout,
        text: &str,
        r: elements::Rect,
    ) {
        let height = (r.h * 0.45).max(8.0) as u32;
        let Some(tex) = self.font.glyph(text, height) else {
            return;
        };
        let (tw, th) = (tex.width as f32, tex.height as f32);
        let x = r.x + 14.0;
        let y = r.y + (r.h - th) / 2.0;
        let verts = elements::Rect { x, y, w: tw, h: th, color: T_MENU }
            .to_clip_text_vertices(layout, T_MENU);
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
        let by = (s - BTN) / 2.0;
        self.back = elements::Rect { x: PAD, y: by, w: BTN, h: BTN, color: C_BTN };
        self.forward = elements::Rect { x: PAD + BTN + GAP, y: by, w: BTN, h: BTN, color: C_BTN };
        self.reload = elements::Rect { x: PAD + 2.0 * (BTN + GAP), y: by, w: BTN, h: BTN, color: C_BTN };
        // Caption menempel tepi kanan (tinggi penuh strip); menu di kiri
        // cluster caption, URL bar berhenti di menu.
        self.close = elements::Rect { x: wf - CAP_W, y: 0.0, w: CAP_W, h: s, color: C_TOOLBAR };
        self.maximize = elements::Rect { x: wf - 2.0 * CAP_W, y: 0.0, w: CAP_W, h: s, color: C_TOOLBAR };
        self.minimize = elements::Rect { x: wf - 3.0 * CAP_W, y: 0.0, w: CAP_W, h: s, color: C_TOOLBAR };
        self.menu = elements::Rect { x: wf - 3.0 * CAP_W - GAP - BTN, y: by, w: BTN, h: BTN, color: C_BTN };
        let url_x = PAD + 3.0 * (BTN + GAP);
        self.url = elements::Rect {
            x: url_x,
            y: (s - URL_H) / 2.0,
            w: (self.menu.x - GAP - url_x).max(0.0),
            h: URL_H,
            color: C_URL,
        };
        let panel_w = MENU_W.min((wf - PAD * 2.0).max(0.0));
        // Panel menempel di bawah tombol menu (tepi kanan panel = tepi kanan menu).
        self.menu_panel = elements::Rect { x: (self.menu.x + self.menu.w - panel_w).max(0.0), y: s + 6.0, w: panel_w, h: MENU_ROW_H * 2.0 + 12.0, color: C_MENU };
        self.menu_reload = elements::Rect { x: self.menu_panel.x, y: self.menu_panel.y + 4.0, w: panel_w, h: MENU_ROW_H, color: C_MENU };
        self.menu_home = elements::Rect { x: self.menu_panel.x, y: self.menu_reload.y + MENU_ROW_H + 4.0, w: panel_w, h: MENU_ROW_H, color: C_MENU };
        if !self.back_on {
            self.back.color = C_BTN_OFF;
        }
        if !self.fwd_on {
            self.forward.color = C_BTN_OFF;
        }
        if self.editing {
            self.url.color = C_URL_FOCUS;
        }
        let toolbar = elements::Rect { x: 0.0, y: 0.0, w: wf, h: s, color: C_TOOLBAR };
        let mut quads: Vec<&elements::Rect> = vec![&toolbar, &self.back, &self.forward, &self.reload, &self.menu, &self.url, &self.minimize, &self.maximize, &self.close];
        if self.menu_open {
            quads.push(&self.menu_panel);
        }
        let mut verts = Vec::new();
        for q in &quads {
            verts.extend_from_slice(&q.to_clip_vertices(&layout));
        }
        self.renderer.update_vertices(&verts);
    }
}
