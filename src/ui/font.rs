use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;

/// Glyph siap pakai di GPU: mask alpha (R8) + bind group yang sudah terikat.
#[derive(Clone)]
pub struct GlyphTex {
    pub view: wgpu::TextureView,
    pub bind_group: wgpu::BindGroup,
    pub width: u32,
    pub height: u32,
}

/// Rasterisasi teks via GDI klasik (ADR 0009): gdi32, BUKAN COM, jadi
/// invariant "ui/ tanpa COM" utuh. DrawTextW putih-di-hitam ke DIB section
/// 32bpp → kanal merah = coverage → tekstur wgpu R8. Cache per (teks, tinggi)
/// supaya mengetik/menggambar ulang tidak raster berulang.
pub struct FontRaster {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    sampler: wgpu::Sampler,
    bgl: wgpu::BindGroupLayout,
    cache: HashMap<(String, u32), GlyphTex>,
}

impl FontRaster {
    pub fn new(
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        sampler: wgpu::Sampler,
        bgl: wgpu::BindGroupLayout,
    ) -> Self {
        Self { device, queue, sampler, bgl, cache: HashMap::new() }
    }

    /// Mask alpha untuk `text` pada tinggi `height_px` fisik. None bila
    /// rasterisasi GDI gagal (jarang; caller mengabaikan sprite-nya).
    pub fn glyph(&mut self, text: &str, height_px: u32) -> Option<GlyphTex> {
        if text.is_empty() || height_px == 0 {
            return None;
        }
        let key = (text.to_string(), height_px);
        if let Some(g) = self.cache.get(&key) {
            return Some(g.clone());
        }
        let (mask, w, h) = Self::rasterize(text, height_px)?;

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph mask"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        // Nama tipe wgpu 31 (TexelCopy*, by value): hasil probe compiler.
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &mask,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&Default::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glyph bind group"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let glyph = GlyphTex { view, bind_group, width: w, height: h };
        self.cache.insert(key, glyph.clone());
        Some(glyph)
    }

    fn rasterize(text: &str, height_px: u32) -> Option<(Vec<u8>, u32, u32)> {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let hdc_screen = GetDC(None);
            let hdc = CreateCompatibleDC(None);
            let _ = ReleaseDC(None, hdc_screen);
            if hdc.is_invalid() {
                return None;
            }

            let font = CreateFontW(
                -(height_px as i32),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_TT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                windows::core::w!("Segoe UI"),
            );
            if font.is_invalid() {
                let _ = DeleteDC(hdc);
                return None;
            }
            let old_font = SelectObject(hdc, HGDIOBJ(font.0));
            let _ = SetBkMode(hdc, TRANSPARENT);
            let _ = SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0x00FFFFFF));

            // Ukur dulu (DT_CALCRECT), lalu raster sungguhan di bitmap sekenya.
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let _ = DrawTextW(hdc, &mut wide, &mut r, DT_CALCRECT | DT_NOPREFIX | DT_SINGLELINE);
            let w = (r.right - r.left).max(1) as u32 + 2;
            let h = (r.bottom - r.top).max(1) as u32 + 2;

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                bmiColors: [RGBQUAD::default(); 1],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            if bits.is_null() {
                let _ = SelectObject(hdc, old_font);
                let _ = DeleteObject(HGDIOBJ(font.0));
                let _ = DeleteDC(hdc);
                return None;
            }
            let _ = SelectObject(hdc, HGDIOBJ(bmp.0));
            let mut r2 = RECT { left: 1, top: 1, right: (w - 1) as i32, bottom: (h - 1) as i32 };
            let _ = DrawTextW(hdc, &mut wide, &mut r2, DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER);

            let mut mask = vec![0u8; (w as usize) * (h as usize)];
            let bgra =
                std::slice::from_raw_parts(bits as *const u8, (w as usize) * (h as usize) * 4);
            for (i, px) in mask.iter_mut().enumerate() {
                *px = bgra[i * 4 + 2]; // putih-di-hitam → kanal R = coverage
            }

            let _ = SelectObject(hdc, old_font);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteObject(HGDIOBJ(font.0));
            let _ = DeleteDC(hdc);
            Some((mask, w, h))
        }
    }
}
