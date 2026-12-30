# ADR 0002 — wgpu shell, custom immediate-mode renderer, wave theme

Status: Accepted

## Context
Madify's GDI shell is CPU-bound and janks next to the GPU-composited WebView2
surface. The new Dreamy brand also needs a distinct look (Madify: Ember /
volcano → Dreamy: waves / ombak).

## Decision
Port Madify's custom immediate-mode renderer (gfx.rs / ui.rs / scene.rs
patterns, MIT) to wgpu, and rebase the theme system on a wave palette and
motif. Target hardware 8 GB RAM + iGPU: single shared wgpu device, D3D12
backend, no MSAA (rule R6).

## Consequences
- Slower than adopting a UI framework (egui) — accepted for pixel-level
  control and continuity with the Madify look.
- Compositing WebView2 HWNDs over the wgpu swap chain is the top project
  risk and must be prototyped in M1 before any further UI work.
