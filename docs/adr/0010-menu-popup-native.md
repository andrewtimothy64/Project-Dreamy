# ADR 0010 — Menu utama memakai popup native Win32

Status: Accepted

## Context
Panel menu digambar shell wgpu, tetapi child HWND WebView2 selalu melukis di
atasnya (airspace), sehingga menu terpotong. Memotong bounds view mengosongkan
kolom halaman dan tetap terbatas tinggi jendela, padahal item menu akan
bertambah.

## Decision
`app::menu::AppMenu` (modul baru) menampilkan `TrackPopupMenu`. Panel menu di
`Shell` (`menu_band`, `ShellHit::MenuReload/MenuHome`) dihapus. Menu dibuka
lewat pesan `WM_APP + 1` yang ditangani `window_proc` tanpa meminjam `Window`,
karena menu menjalankan message loop sendiri.

## Consequences
- Item tidak terpotong; scroll dan navigasi keyboard gratis dari Windows.
- Tampilan mengikuti Windows, bukan tema ombak. Menu bertema kelak butuh
  jendela popup sendiri (atau owner-draw) dan ADR baru.
