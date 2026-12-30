use super::layout::Layout;
use super::renderer::{TextVertex, Vertex};

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: [f32; 4],
}

impl Rect {
    /// Quad px layar → 6 vertex clip space (0,0 = kiri-atas, +y ke bawah).
    pub fn to_clip_vertices(&self, layout: &Layout) -> [Vertex; 6] {
        let (x0, x1, y0, y1) = self.corners(layout);
        let v = |position: [f32; 2]| Vertex { position, color: self.color };
        [
            v([x0, y0]),
            v([x1, y0]),
            v([x0, y1]),
            v([x1, y0]),
            v([x1, y1]),
            v([x0, y1]),
        ]
    }

    /// Quad px layar → 6 vertex teks (uv penuh 0..1, tint per-vertex).
    pub fn to_clip_text_vertices(&self, layout: &Layout, tint: [f32; 4]) -> [TextVertex; 6] {
        let (x0, x1, y0, y1) = self.corners(layout);
        let v = |position: [f32; 2], uv: [f32; 2]| TextVertex { position, uv, tint };
        [
            v([x0, y0], [0.0, 0.0]),
            v([x1, y0], [1.0, 0.0]),
            v([x0, y1], [0.0, 1.0]),
            v([x1, y0], [1.0, 0.0]),
            v([x1, y1], [1.0, 1.0]),
            v([x0, y1], [0.0, 1.0]),
        ]
    }

    fn corners(&self, layout: &Layout) -> (f32, f32, f32, f32) {
        let lw = layout.width.max(1.0);
        let lh = layout.height.max(1.0);
        let cx = |px: f32| px / lw * 2.0 - 1.0;
        let cy = |py: f32| 1.0 - py / lh * 2.0;
        (cx(self.x), cx(self.x + self.w), cy(self.y), cy(self.y + self.h))
    }
}
