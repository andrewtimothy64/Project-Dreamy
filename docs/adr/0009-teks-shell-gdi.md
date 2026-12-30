# ADR 0009 — Teks shell via rasterisasi GDI

Status: accepted (2026-12-30)

## Context

M1.4 butuh teks yang terbaca di shell: URL di address bar, glyph tombol
(back/forward/menu), nanti judul tab dan item menu. Kondisi repo:

- R5: approved set tidak punya font/teks crate; egui sudah ada di Cargo.toml
  tapi `egui-wgpu` konflik versi dengan `wgpu 31` (session log 2026-12-29,
  Plan B = custom minimal renderer — sudah jalan).
- Invariant: `src/ui/` dilarang COM dan network (ARCHITECTURE/AGENTS).
- Target: 8 GB RAM, iGPU; render on-demand (WM_PAINT), bukan 60 fps terus.

## Decision

Rasterisasi string jadi **mask alpha** lewat GDI klasik (gdi32/user32 —
bukan COM, jadi I4 utuh), lalu upload ke wgpu sebagai tekstur `R8Unorm`:

1. `CreateCompatibleDC` + `CreateDIBSection` 32bpp top-down (bitmap baru
   terisi nol = latar hitam).
2. `CreateFontW` (Segoe UI, tinggi = px fisik yang diminta) +
   `SetTextColor(putih)` + `SetBkMode(TRANSPARENT)` + `DrawTextW`
   (`ANTIALIASED_QUALITY`, bukan ClearType — hindari fringing subpixel).
3. Kanal merah DIB = coverage → `queue.write_texture` R8.
4. GPU: pipeline kedua (`vs_text`/`fs_text`), vertex = position+uv+tint;
   fragment = `pow(tint.rgb, 2.2)` dengan alpha = `tex.r * tint.a`
   (encode sRGB sama seperti pipeline rect — lihat session log 2026-12-30).
5. Cache `(string, height_px) → GlyphTex { view, bind_group, w, h }` di
   `src/ui/font.rs` (`FontRaster`); bind group dibuat sekali per glyph.

Modul baru: `src/ui/font.rs`. Tidak ada dependency crate baru (feature
`Win32_Graphics_Gdi` sudah diaktifkan sejak awal).

## Alternatives considered

- **Embed bitmap font (mis. 8x8 publik domain):** nol FFI, tapi tanpa
  Unicode/anti-alias, jelek untuk URL internasional; data font panjang.
- **egui/egui-wgpu:** konflik versi dengan wgpu 31 (terbukti di riset
  2026-12-29); menarik seluruh engine UI padahal Plan B chosen.
- **DirectWrite/Direct2D:** teks bagus, tapi COM — butuh pengecualian
  invariant I4 untuk `src/ui/`; terlalu berat untuk kebutuhan mask.
- **GDI+ (`Gdiplus`):** COM juga; ditolak dengan alasan sama.

## Consequences

- Teks shell bergantung font sistem (Segoe UI) — konsisten dengan v1
  Windows-only; i18n string tetap lewat modul i18n (R10) saat hadir.
- Rasterisasi terjadi di thread UI saat WM_PAINT; cache membuat glyph
  berulang (URL stabil) gratis. Worst case: mengetik URL = 1 raster per
  keystroke untuk string pendek — dapat diterima di M1; ukur lagi bila perlu.
- `FontRaster` tidakpure (GDI global) → dikecualikan dari aturan unit test
  R11 (sama seperti shell); uji manual per acceptance ROADMAP.
