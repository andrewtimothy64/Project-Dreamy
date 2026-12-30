pub mod renderer;
pub mod elements;
pub mod layout;
pub mod font;

use font::FontRaster;
use layout::Layout;

/// Strip atas milik shell, px logis @96 dpi (selaras SHELL_TOP di window.rs).
const SHELL_TOP_LOGIS: i32 = 88;

const BTN: f32 = 40.0;
const PAD: f32 = 12.0;
const URL_H: f32 = 36.0;

const C_TOOLBAR: [f32; 4] = [0.11, 0.11, 0.13, 1.0];
const C_BTN: [f32; 4] = [0.28, 0.28, 0.31, 1.0];
const C_BTN_OFF: [f32; 4] = [0.17, 0.17, 0.19, 1.0];
const C_URL: [f32; 4] = [0.2, 0.2, 0.23, 1.0];
const C_URL_FOCUS: [f32; 4] = [0.16, 0.22, 0.34, 1.0];

const T_GLYPH_ON: [f32; 4] = [0.92, 0.92, 0.94, 1.0];
const T_GLYPH_OFF: [f32; 4] = [0.5, 0.5, 0.53, 1.0];
const T_URL: [f32; 4] = [0.88, 0.88, 0.9, 1.0];

/// Region toolbar yang bisa diklik Window (koordinat px client).
#[derive(Clone, Copy, PartialEq)]
pub enum ShellHit {
    Back,
    Forward,
    Menu,
    UrlBar,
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
    back: elements::Rect,
    forward: elements::Rect,
    menu: elements::Rect,
    url: elements::Rect,
}

impl Shell {
    /// `format` = format surface target, diteruskan dari surface config window.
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
            back: blank(C_BTN),
            forward: blank(C_BTN),
            menu: blank(C_BTN),
            url: blank(C_URL),
        }
    }

    /// Dipanggil window saat dibuat dan setiap WM_SIZE: ukuran client dalam
    /// px fisik + dpi monitor. Toolbar dibangun ulang dari sini.
    pub fn set_size(&mut self, width: u32, height: u32, dpi: u32) {
        if width == self.width && height == self.height {
            return;
        }
        self.width = width;
        self.height = height;
        self.strip = (dpi.max(96) as i32) * SHELL_TOP_LOGIS / 96;
        self.relayout();
    }

    /// State aktif tombol back/forward (driven `Ev::Nav`).
    pub fn set_enabled(&mut self, back: bool, forward: bool) {
        if back == self.back_on && forward == self.fwd_on {
            return;
        }
        self.back_on = back;
        self.fwd_on = forward;
        self.relayout();
    }

    /// URL bar dalam mode edit: klik user menguasainya dari webview.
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

    /// Prehit klik (px client → region). di-strip luar URL bar adalah
    /// wilayah caption (drag jendela), bukan klik shell.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<ShellHit> {
        if y < 0.0 || y >= self.strip as f32 {
            return None;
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
        if self.contains(&self.menu, x, y) {
            return Some(ShellHit::Menu);
        }
        None
    }

    /// Gambar ke render pass yang SUDAH terbuka di encoder window. Shell
    /// tidak boleh membuat encoder/submit sendiri: encoder kedua yang
    /// disubmit lebih dulu membuat hasil clear menimpa shell (UI kosong).
    /// `url_text` = teks yang tampil di URL bar (url tab, atau buffer edit).
    pub fn draw(&mut self, pass: &mut wgpu::RenderPass<'_>, url_text: &str) {
        self.renderer.draw(pass);
        if self.width == 0 || self.height == 0 {
            return;
        }
        let layout = Layout::new(self.width as f32, self.height as f32);
        // Rect disalin (Copy) dulu: draw_label butuh &mut self (font cache).
        let (back, forward, menu, back_on, fwd_on) =
            (self.back, self.forward, self.menu, self.back_on, self.fwd_on);
        self.draw_label(pass, &layout, "←", back, back_on);
        self.draw_label(pass, &layout, "→", forward, fwd_on);
        self.draw_label(pass, &layout, "≡", menu, true);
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

    fn contains(&self, r: &elements::Rect, x: f32, y: f32) -> bool {
        r.w > 0.0 && x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
    }

    /// Geometry dalam px layar (0,0 = kiri-atas client); konversi ke clip
    /// space terjadi di Rect::to_clip_vertices.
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
        self.forward = elements::Rect {
            x: PAD * 2.0 + BTN,
            y: by,
            w: BTN,
            h: BTN,
            color: C_BTN,
        };
        self.menu = elements::Rect { x: wf - PAD - BTN, y: by, w: BTN, h: BTN, color: C_BTN };
        self.url = elements::Rect {
            x: PAD * 2.0 + BTN * 2.0,
            y: (s - URL_H) / 2.0,
            w: (wf - (PAD * 3.0 + BTN * 3.0)).max(0.0),
            h: URL_H,
            color: C_URL,
        };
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
        let quads = [&toolbar, &self.back, &self.forward, &self.menu, &self.url];

        let mut verts = Vec::new();
        for q in &quads {
            verts.extend_from_slice(&q.to_clip_vertices(&layout));
        }
        self.renderer.update_vertices(&verts);
    }
}
