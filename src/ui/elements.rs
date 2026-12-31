use super::layout::Layout;
use super::renderer::{TextVertex, Vertex};

#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: [f32; 4],
    /// Radius sudut (px). 0 = persegi; >0 = rounded rect via tessellation.
    pub radius: f32,
}

impl Rect {
    /// Quad px layar → vertex clip space (0,0 = kiri-atas, +y ke bawah).
    /// Radius > 0: polygon sudut membulat (4 segmen per sudut), di-triangulasi
    /// sebagai fan dari titik pertama — shader/pipeline tidak perlu berubah.
    pub fn to_clip_vertices(&self, layout: &Layout) -> Vec<Vertex> {
        let r = self.radius.min(self.w * 0.5).min(self.h * 0.5);
        if r < 1.0 {
            let (x0, x1, y0, y1) = self.corners(layout);
            let v = |position: [f32; 2]| Vertex { position, color: self.color };
            return vec![
                v([x0, y0]),
                v([x1, y0]),
                v([x0, y1]),
                v([x1, y0]),
                v([x1, y1]),
                v([x0, y1]),
            ];
        }
        const SEG: usize = 4;
        // Pusat lingkaran sudut, berurutan searah jarum jam (px, +y ke bawah),
        // dengan rentang sudut awal→akhir tiap busur.
        // +y ke bawah: -π/2 menunjuk ke atas, π ke kiri.
        use std::f32::consts::{FRAC_PI_2, PI};
        let centers = [
            (self.x + r, self.y + r, -PI, -FRAC_PI_2),
            (self.x + self.w - r, self.y + r, -FRAC_PI_2, 0.0),
            (self.x + self.w - r, self.y + self.h - r, 0.0, FRAC_PI_2),
            (self.x + r, self.y + self.h - r, FRAC_PI_2, PI),
        ];
        let mut pts: Vec<[f32; 2]> = Vec::with_capacity(4 * (SEG + 1));
        for (cx, cy, a0, a1) in centers {
            for i in 0..=SEG {
                let a = a0 + (a1 - a0) * i as f32 / SEG as f32;
                pts.push([cx + r * a.cos(), cy + r * a.sin()]);
            }
        }
        let mut verts = Vec::with_capacity(6 * (pts.len() - 2));
        for i in 1..pts.len() - 1 {
            for p in [pts[0], pts[i], pts[i + 1]] {
                verts.push(Vertex { position: Self::clip_point(layout, p), color: self.color });
            }
        }
        verts
    }

    fn clip_point(layout: &Layout, p: [f32; 2]) -> [f32; 2] {
        let lw = layout.width.max(1.0);
        let lh = layout.height.max(1.0);
        [p[0] / lw * 2.0 - 1.0, 1.0 - p[1] / lh * 2.0]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_rect_is_mirror_symmetric() {
        let rect = Rect { x: 0.0, y: 0.0, w: 100.0, h: 40.0, color: [1.0; 4], radius: 10.0 };
        let verts = rect.to_clip_vertices(&Layout::new(100.0, 40.0));
        let has = |x: f32, y: f32| {
            verts.iter().any(|v| (v.position[0] - x).abs() < 1e-4 && (v.position[1] - y).abs() < 1e-4)
        };
        for v in &verts {
            let [x, y] = v.position;
            assert!(has(-x, y) && has(x, -y), "tidak simetris di ({x}, {y})");
        }
    }
}
