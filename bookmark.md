# bookmark.md — Dreamy code map

Read this first. It maps the program flow so you never need to read every file.
Kept in sync with the code by rule R4 (AGENTS.md): any commit that changes
flow updates this file too. If they disagree, the code is truth and this file
must be fixed in the same commit.

## Program flow (one paragraph)

`main.rs` builds the root object `App` (GUI subsystem, no console).
`App::run` sets per-monitor-v2 DPI, initializes COM, then wgpu: instance,
enumerate adapters — via the hand-rolled `block_on` (no async runtime;
ADR 0007). It registers the Win32 window class, creates the first HWND,
then walks every enumerated adapter — `request_device` + try `Window::create`
on it — until one adapter can present to this window's monitor (mixed
GPU/virtual-monitor machines make the "high performance" adapter non-viable;
ADR 0007 note). The winning `Window` is heap-allocated and its pointer
stored in GWLP_USERDATA. One process-wide message loop dispatches by HWND;
From M1 the window is frameless: `WM_NCCALCSIZE` drops the caption (the top
SHELL_TOP strip is shell territory; when maximized a frame_px inset is kept
so the window doesn't cover the taskbar) and `WM_NCHITTEST` maps that strip
to HTCAPTION (OS-native drag + double-click maximize) with the top edge and
corners to HTTOP*. `WM_DPICHANGED` rescales the window and updates the
per-window dpi; `WM_GETMINMAXINFO` sets the minimum size.
`Window::on_message` also handles WM_SIZE (reconfigure), WM_PAINT (render),
WM_ERASEBKGND, and WM_DESTROY (GWLP_USERDATA cleared, PostQuitMessage ends
the loop, then the windows are dropped).
From M1.2: each `Window` also owns a `WebView2Mesin` (engine/webview2.rs) and
a tab list. `App` starts the engine before `ShowWindow` (tabs must exist:
ShowWindow fires WM_SIZE); environment + controller creation are async —
completion arrives as `Ev::EnvReady` / `Ev::ViewReady` in the engine's event
queue, which `App` drains after every `DispatchMessageW`, routed by
GWLP_USERDATA (per-window, I5-ready). `EnvReady` → `ensure_view` (controller
created in the HWND region below the SHELL_TOP strip) → `ViewReady` →
`attach` (navigate + focus + layout). COM never leaves src/engine/ (I4).
URL bar edit: click → `start_url_edit` takes keyboard focus from the view
(`SetFocus`); `WM_CHAR`/`WM_KEYDOWN` edit `url_buffer`; Enter navigates, Esc
cancels (both return focus to the view); `WM_KILLFOCUS` cancels in place.
Caption buttons (min/max/close, Madify-style flat cluster at the right edge
of the strip) are drawn by `Shell` and wired in `WM_LBUTTONDOWN`
(`ShowWindow` / `DestroyWindow`); `WM_SIZE` syncs the maximize/restore glyph
via `IsZoomed`. Menu: the menu button posts `WM_APP+1`; `window_proc`
handles it without holding a `Window` borrow and calls `AppMenu::show`
(native `TrackPopupMenu`, above WebView2; ADR 0010), then `run_menu`.
Shell layout is two rows (SHELL_TOP 94 @96dpi): tab
row (38, active-tab quad + caption, `draw` gets the active tab title) over a
toolbar row (56, flat nav glyphs + rounded-pill URL bar). Rounded rects are
CPU-tessellated in `Rect::to_clip_vertices` (radius field, fan triangulation);
shader/pipeline unchanged.

## Module map

| Module | Object(s) | Responsibility | Status |
|---|---|---|---|
| `src/main.rs` | — | entry point; GUI subsystem; dead_code allow on engine | M0 ✅ |
| `src/app/mod.rs` | — | declares `app` + `tab` + `window` | M0 ✅ |
| `src/app/app.rs` | `App` | root object: wgpu init, window class, HWND, message loop, cleanup; engine start + per-window event drain; `block_on` + `noop_waker` + `exe_dir` helpers | M0 ✅ + M1.2 |
| `src/app/window.rs` | `Window`, `Hwnd` | one HWND: wgpu surface, on-demand render, frameless non-client (M1.1), tabs + engine + event queue (M1.2), resize, destroy; `Hwnd: HasWindowHandle`; M2.1: multi-tab (activate/close/reopen, Ctrl+T/W/Tab/1–9, middle-click); M2.2: pinned (double-click / Ctrl+Shift+P, reorder) | M2.2 (pinned) |
| `src/app/tab.rs` | `Tab` | one web view: stable `id` (bukan indeks), url, title, view id, creating flag, `pinned` (sleep tier / audible / excluded arrive M5) | M2.2 ✅ |
| `src/app/policy.rs` | `SleepPolicy` | global hibernation state machine (ADR 0003) | M5 |
| `src/app/profiles.rs` | `ProfileRegistry` | CRUD + one-time migration (ADR 0004) | M4 |
| `src/engine/mesin.rs` | `trait Mesin` | engine contract (revised for async readiness, ADR 0008): `Ev`, `ViewId`, `ViewHost`, `MesinError`; M2.1: `set_visible` (hanya tab aktif yang tampil) | M2.1 ✅ |
| `src/engine/webview2.rs` | `WebView2Mesin` | v1 engine; COM confined here (I4); event queue drained by the owning Window (ADR 0008) | M1.2 ✅ |
| `src/ui/` | `Shell`, `Renderer`, `Rect`, `Layout`, `ShellHit`, `FontRaster` | wgpu shell: toolbar + glyph + teks URL (ADR 0009: raster GDI→mask R8→tekstur, cache per string+tinggi); `hit_test` klik; `set_enabled` (Ev::Nav) + `set_editing`; `url_char_at` invers `draw_url_text` (klik/drag/double-click); `set_loading` (bar tepi bawah strip, via `relayout`); M2.1: strip multi-tab (`Tab`/`TabClose`/`NewTab` di `ShellHit`, lebar menyusut rata) | M2.1 (multi-tab) |
| `src/net/` | — | DoH, ad/tracker blocking, HTTPS-first | M3 |
| `src/app/menu.rs` | `AppMenu` | native popup menu, daftar item | M1 |
| `src/store/` | — | settings.json, profiles.json, per-profile data | M1 / M4 |
| `src/feat/` | — | downloads, passwords, i18n, update, portable, import | M7 |

## Session log (newest first)

> **R12 (AGENTS.md)** — sesi AI mana pun: BACA bagian ini PERTAMA setelah
> context reset / compaction / ganti AI, lalu baru kode. Setiap selesai satu
> pekerjaan, append 1–3 baris (apa yang berubah, status, langkah/suspek
> berikutnya). Entri yang topiknya sudah close di-rotate (dibuang).

- **M2 progress & push (session ini):** M2.1 terverifikasi sebagian (new tab + `×`), M2.2 pinned dikerjakan, dan bug tutup-tab-kanan diperbaiki via `show_active()` — semuanya masih MENUNGGU `build.ps1 -Test` (tidak ada toolchain di sesi ini). Yang di-push ke `main` di session ini: `src/app/tab.rs`, `src/app/window.rs`, `src/engine/mesin.rs`, `src/engine/webview2.rs`, `src/ui/mod.rs`, `ROADMAP.md`, `bookmark.md` ini. Sisa M2: favicon (butuh keputusan desain, lihat entri pinned). M1 tetap `[x]` pending tester verification (checklist di ROADMAP).
- **M2 bug: tutup tab kanan -> tab kiri kosong.** Root cause: `close_tab` meng-assign `self.active` dulu lalu panggil `activate()`, yang early-return saat `i == self.active` — `layout_views()` tidak jalan, tab pengganti tetap `SetIsVisible(false)`. Fix: `activate()` kini delegasi ke `show_active()` (reset loading/Nav + layout + fokus + redraw); `close_tab` memanggil `show_active()` langsung tanpa lewat guard. MENUNGGU `build.ps1 -Test` + uji: tutup tab kanan (aktif), tutup tab tengah, tutup tab terakhir.
- **M2 increment 2 — pinned:** `Tab.pinned`; tab pinned 40px di kiri strip, tanpa judul/`×`, klik tengah tidak menutupnya. Toggle: double-click tab atau Ctrl+Shift+P; `toggle_pin` mengurutkan ulang (pinned dulu, urutan relatif terjaga, aktif mengikuti id). `Shell::draw` kini menerima (judul, aktif, pinned) dan me-relayout bila flag berubah. BELUM di-build — MENUNGGU `build.ps1 -Test` + uji: pin tab tengah -> pindah ke kiri & menyempit, unpin kembali, klik tengah pinned tidak menutup. Sisa M2: favicon (butuh keputusan: WebView2 `FaviconChanged` + decode ikon tanpa crate gambar baru — R5).
- **M2.1 VERIFIKASI AWAL LULUS** (user, screenshot): build lolos (6 warning `dead_code` lama di `mesin.rs`, bukan error), new tab via `+` berhasil, tab bisa ditutup via `×` di tab aktif. Belum diverifikasi: switch antar-tab tanpa reload, Ctrl+T/W/Tab/1–9, Ctrl+Shift+T, klik tengah, tutup tab terakhir. Lanjut increment 2: pinned.
- **M2.1 fix compile (2 error):** `Vec::remove` mengembalikan `Tab` langsung (bukan `Option`) di jalur tutup-tab-terakhir; loop `self.tabs.iter()` di `Shell::draw` diganti indeks-based karena `draw_tab_text` butuh `&mut self`. MENUNGGU `build.ps1 -Test` ulang.
- **M2 increment 1 — multi-tab inti:** `Tab` kini punya `id` stabil (bukan indeks, tabrakan id saat tutup/buka lagi tertutup); `Mesin::set_visible` (WebView2 `SetIsVisible`) — `layout_views` hanya menampilkan tab aktif. `Window`: `new_tab`/`activate`/`close_tab`/`reopen_closed`/`cycle_tab`/`switch_tab` (Ctrl+T, Ctrl+W, Ctrl+Shift+T, Ctrl+Tab/Shift+Tab, Ctrl+1–9, klik tab, `+`, `×` di tab aktif, klik tengah menutup); tab terakhir ditutup diganti NTP baru, view yang jadi setelah tab ditutup di-`discard` (tidak yatim). `Shell::draw` kini menerima daftar (judul, aktif) dan me-relayout strip bila jumlah/aktif berubah. Test: `Tab::new` id + `active_after_close`. BELUM di-build (tidak ada toolchain di sesi ini) — MENUNGGU `build.ps1 -Test` + uji: 3 tab navigasi berbeda, switch tanpa halaman tertutup, tutup tab tengah/terakhir, Ctrl+Shift+T, klik tengah. Belum M2: pinned, favicon. Suspek: state back/forward tab baru abu-abu sampai event `Nav` berikutnya.
- **Sinkronisasi ke GitHub SELESAI (sebelum M2):** folder lokal bukan git repo (tidak ada `.git`), jadi sinkronisasi per-file lewat GitHub API (`createOrUpdateFile`, SHA blob remote sebagai basis). Ter-push ke `main`: `Cargo.toml` + `src/engine/webview2.rs` (`71c204f`), `ROADMAP.md` penutupan M1 (`e61c0ad`), `src/ui/mod.rs` (`4427565`), `src/app/window.rs` (`a3cc9a8`), dan `bookmark.md` ini (commit berikutnya). Isi yang disinkronkan sejak `8889af5`: fix compile 19+4 (windows 0.62.2 / webview2-com 0.39), model edit address bar (kursor/seleksi, clipboard, word-nav, `url_char_at`), NTP Brave + jam/ucapan, loading bar + `set_size` cek `strip`, penutupan M1 pending tester. Verifikasi manual 1–6 lulus di laptop owner; loading/DPI cross-monitor/compositing tetap pending tester (checklist di `ROADMAP.md`). `Cargo.lock` tidak berubah. NEXT: M2 multi-tab.
- **M1 DITUTUP oleh keputusan owner (pending tester verification):** `ROADMAP.md` M1 `[x]`, M2 jadi `[~]` current. Bukan klaim terverifikasi penuh — checklist tester (build+smoke, loading bar, regresi 1–6, DPI cross-monitor, compositing/RAM) ditulis di bawah M1 di ROADMAP; gagal item 1–4 = M1 dibuka lagi `[~]` sebelum merge M2, item 5 (subjektif/performa) = follow-up. Loading bar + fix `set_size`/DPI di increment sebelumnya belum di-build — itu item tester #1/#2, bukan fakta lolos.
- **Verifikasi manual 1–6 LULUS** (user, laptop): Ctrl+L/Alt+D/F6, klik/drag/double-click address bar, Ctrl+←/→/Backspace/Delete, Ctrl+C/X/V, NTP jam+ucapan, menu+caption. Sisa M1: indikator loading + DPI cross-monitor. Increment close-out: `Ev::Loading`/`Loaded` kini `Shell::set_loading` — bar biru 3px di tepi bawah strip via `relayout` (indeterminate, `Ev` tanpa persen); `Shell::set_size` kini juga cek `strip` agar DPI berubah tanpa resize fisik tetap me-relayout. Cache `FontRaster`/`present_mode` sengaja TIDAK diubah — belum diukur. MENUNGGU `build.ps1 -Test` + uji: bar muncul saat navigasi lambat & hilang saat selesai; pindah monitor DPI berbeda (strip + view_rect + glyph caption).
- **Ronde 2 (4 error + 2 warning):** `CLIPBOARD_FORMAT.0` ternyata `u16`, bukan `u32` → `CF_UNICODETEXT.0 as u32` di 3 pemakaian clipboard. `GlobalFree` tidak diekspos crate `windows` 0.62 sama sekali (hanya `windows-sys`) → deklarasi `extern "system"` lokal kernel32, pola sama dengan `GetCurrentThreadId` di app.rs. Warning `unused_unsafe` di `GetKeyState` dihapus (sudah di dalam `unsafe` blok `View::make`). Masih MENUNGGU `build.ps1 -Test` — bila lolos, semua 19+4 error tertutup.
- **Fix 19 error compile (windows 0.62.2 + webview2-com 0.39):** (1) `Cargo.toml` +`Win32_System_Memory`/`Win32_System_Ole`; `CF_UNICODETEXT` pindah ke `System::Ole` (`CLIPBOARD_FORMAT`, dipakai `.0` karena API clipboard 0.62 menerima `u32`); `SYSTEMTIME` di `Foundation`, `GetLocalTime` di `System::SystemInformation` dan kini by-value. (2) `GlobalLock` 0.62 mengembalikan pointer mentah (bukan `Result`) — null-check; `paste_text` kini `OpenClipboard` dulu (sebelumnya `GetClipboardData` tanpa buka). (3) `Shell::url_char_at` (invers `advance_x`, ambang tengah-glyph) + helper `word_left`/`word_right`/`word_range_at` (kata = run alfanumerik) + wiring Ctrl+←/→/Backspace/Delete yang sebelumnya tidak ada. (4) `AcceleratorKeyPressed` milik `ICoreWebView2Controller` (bukan `_3`), `VirtualKey(&mut u32)` + `KeyEventKind`; tidak ada `KeyEventState` di 0.39 — Ctrl/Alt dibaca `GetKeyState`. Test baru: word nav/range. BELUM diverifikasi build di Windows (tidak ada toolchain di sesi ini) — NEXT: `build.ps1 -Test`, suspek bila masih merah: `GlobalFree`/`GlobalUnlock` signature, `VK_CONTROL.0` di webview2.rs.
- **New Tab jam + ucapan ala Madify:** `NTP_TEMPLATE` kini jam besar (`#clock`) + subline ucapan/tanggal (`#sub`), latar aurora CSS + bintang (tanpa gambar eksternal), shortcut Google/YouTube/Gmail di barisan pertama. Jam awal dari Rust `now_parts` (`GetLocalTime`, lokal+DST), JS `tick()` memperbarui tiap 5 detik dengan ambang sama: 05-10 pagi, 11-15 siang, 16-18 sore, selebihnya malam; tanggal Bahasa Indonesia. Unit test: batas ucapan + template berisi jam/skrip. Belum ada: wallpaper picker / tombol Ember (fitur Madify, bukan M1). MENUNGGU `build.ps1 -Test` + uji: jam berdenyut tiap menit, ucapan cocok jam laptop, tanggal benar.
- **Revisi visual address bar (user, screenshot):** (1) biru bukan lagi saat focus — `C_URL_FOCUS` dihapus; pill hanya `C_URL_SELECTED` saat select-all, saat edit biasa warna normal + kursor saja. (2) Kursor melayang: hitung ulang dari ujung advance prefix (`x+1+(lebar_tekstur-2)`, karena `FontRaster` menambah padding 1px kiri/kanan) dan `draw_caret` menengahkan ink `|` pada ujung advance, bukan di tepi tekstur. MENUNGGU uji: klik -> ketik (pill netral, kursor nempel), `Ctrl+A` -> biru semua.
- **Address bar tidak bisa diedit di YouTube:** root cause model edit — `url_buffer` tanpa kursor/seleksi, ketikan selalu `push` di ujung URL panjang, `Ctrl+A` tidak ditangani (tertahan `Some(LRESULT(0))`), jadi Enter menavigasi URL lama + ketikan baru. Fix: `url_cursor` + `url_selected` + `ctrl_down` di `Window`; klik pertama select-all, `Ctrl+A` select-all, `insert_char`/`delete_before`/`delete_after` di posisi kursor, panah/Home/End, Delete. `Shell`: `set_selected` (pill `C_URL_SELECTED` + teks putih), kursor `|` di `draw_url_text`. Belum ada seleksi rentang (Shift+panah) / Ctrl+C/V — sengaja ditunda. MENUNGGU `build.ps1 -Test` + uji: di YouTube klik URL -> ketik langsung mengganti, `Ctrl+A` -> ketik -> Enter pindah, panah/Home + Backspace/Delete di tengah URL.
- **New Tab ala Brave (increment 1, M1):** tab pertama kini `about:newtab` -> data URL `NTP_HTML` (grid shortcut statis + kotak cari tengah, tanpa stats/ads/news/VPN Brave). `navigate_url` menerjemahkan `about:newtab`; `Ev::Source` memetakan balik `data:text/html` ke `about:newtab` dan address bar tampil kosong di NTP. `to_url` kini search-fallback: tanpa titik/port -> `bing.com/search?q=`, plus `encode_query`. Ikon kanan screenshot sengaja TIDAK digambar mati: `+`/`×` tab = M2, shield = M3, bookmark = M7, ekstensi = X1, profil = M4. Unit test baru: search + encoding NTP. MENUNGGU `build.ps1 -Test` + uji Windows: NTP tampil, klik shortcut, cari di NTP & address bar, back/reload dari NTP.
- **Uji Windows (laptop, single-monitor)** — `cargo run` lolos; resize / minimize / maximize terverifikasi. Pindah monitor DPI berbeda BELUM diuji (hanya laptop). Kompositing visual masih jauh dari Brave/Madify → M1 belum ditutup, Visual Shell tetap blocker. Suspek: render shell on-demand saja (`WM_PAINT`/`InvalidateRect`), `Ev::Loading`/`Loaded` diabaikan (tanpa indikator loading), `FontRaster` raster+upload tiap string URL baru (cache tak pernah evict), `present_mode` tidak eksplisit di `get_default_config`, dan airspace: surface wgpu shell vs child HWND WebView2 terpisah (komposit DWM, bukan satu pipeline GPU). NEXT: ukur dulu (frame saat resize/scroll, ketikan URL), jangan lompat ke M2.
- **2027-01-01** — **Tab/address bar miring:** sudut busur di `Rect::to_clip_vertices` tergeser satu kuadran. Fixed + unit test simetri. NEXT: `build.ps1 -Test`, cek menu (klik, Esc, klik di luar) dan bentuk pill.
- **2027-01-01** — **Menu terpotong:** panel wgpu tertutup WebView2 (`view_rect` tidak pernah memotong). Diganti popup native `AppMenu` (ADR 0010); item baru cukup ditambah di `AppMenu::ITEMS`. Label masih literal (utang R10: belum ada modul i18n). MENUNGGU uji Windows.
- **2026-12-31** — **Menu dropdown kompak (fix "mendorong bagian bawah").** Panel menu yang semula `h = tinggi jendela` (membentang sampai dasar layar, menutupi pojok kanan-bawah halaman) diubah jadi dropdown kompak: konstanta baru `MENU_H` ≈ 2 baris (offset + 2×MENU_ROW_H + 8), `menu_panel.h` memakai `MENU_H`, radius panel 8.0. `drop` backdrop kini mengisi pita kanan selebar panel DI BAWAH panel (`y=panel_bottom..h`) menggantikan drop nol-tinggi lama — jadi bagian bawah halaman tidak ikut tertutup panel besar dan tidak ada pita CLEAR kosong. Logika `view_rect`/`menu_band` (klip pita kanan saat menu buka) tak berubah. MENUNGGU `build.ps1 -Test` + uji visual: klik ≡ → panel kompak terlihat, pojok kanan-bawah halaman tidak tertutup panel.

- **2026-12-31** — **Shell dua baris ala Brave/Madify.** `SHELL_TOP` 56→94: baris tab (tab aktif 240px rounded + judul asli, caption pindah ke sini) di atas toolbar (navigasi datar tanpa kotak, URL pill radius 18, menu di tepi kanan toolbar). `Rect` dapat field `radius` + tessellation CPU (shader tidak diubah); panel menu rounded + `drop` backdrop mengisi pita kosong saat menu terbuka. `Ev::Title` kini invalidate agar judul tab ikut berubah. Masih single-tab visual (multi-tab = M2): belum ada favicon, `+`, shield, hover. MENUNGGU `cargo run` di Windows: cek pill/tab/menu + navigasi tetap jalan.
- **2026-12-31** — **Caption + menu hidup (gaya Madify).** `Shell`: cluster caption 3×46px tinggi-strip di tepi kanan (glyph ─/□/❐/✕ via FontRaster), menu pindah ke kiri cluster, panel menu menempel di bawah tombol ≡. Root cause menu mati: panel di bawah strip tertutup child HWND WebView2 → kini `layout_views`/`ensure_view` memakai `view_top()` = strip + `menu_drop_height()` saat menu terbuka, dikembalikan di `close_menu`. `Window`: Min/Max/Close → `ShowWindow`/`DestroyWindow`, glyph restore disinkronkan di `WM_SIZE` via `IsZoomed`. Belum diuji di Windows (tidak ada toolchain di sesi ini) — NEXT: `cargo run`/`build.ps1 -Test`, uji: klik ≡ → panel terlihat + Muat ulang/Beranda jalan, halaman ikut turun; min/max/close di pojok kanan, ikon berubah □↔❐. Catatan: klik halaman di bawah panel saat menu terbuka masih ke WebView2 (menu tidak auto-tutup) dan hover caption belum ada.
- **2026-12-30** — **Root cause tombol mati:** `WM_LBUTTONDOWN` memakai `ScreenToClient` padahal lParam-nya sudah koordinat client → semua klik meleset (kecuali jendela di 0,0). Fixed. MENUNGGU uji klik di Windows.
- **2026-12-30** — 4 fix URL bar/teks shell di-push ke branch `fix/m1-url-bar` (belum di-merge ke `main`). NEXT: di Windows `build.ps1 -Test` + uji visual, baru merge.
- **2026-12-30** — **URL bar terima alamat tanpa skema** (`bing.com` → `https://`), fungsi `to_url` + unit test. Belum ada fallback pencarian. NEXT: `build.ps1 -Test` + uji visual 4 fix hari ini; lalu select-all saat fokus, `Ctrl+L` saat fokus di halaman (butuh AcceleratorKeyPressed di engine).
- **2026-12-30** — **Fix alamat basi di URL bar:** `Ev::Source` tidak memicu redraw dan mengabaikan navigasi same-document (SPA, mis. YouTube). Kini selalu update + invalidate. MENUNGGU uji manual: klik link → alamat ikut berubah.
- **2026-12-30** — **Fix input URL bar:** ketikan tidak sampai (fokus tetap di webview), Backspace/Esc menyisipkan karakter kontrol, layar tak di-redraw. Sekarang `SetFocus` saat edit, Esc batal, `WM_KILLFOCUS` batal. `cargo check` lolos; MENUNGGU uji manual: klik URL bar → ketik/Backspace/Esc/Enter.
- **2026-12-30** — **Fix teks shell saling tindih:** `draw_text` menulis semua quad ke offset 0; `write_buffer` berlaku sebelum encoder jalan → semua sprite tergambar di quad terakhir (URL bar), tombol kosong. Fix: offset per sprite, reset di `Renderer::draw`. Terbukti lewat render offscreen (Linux, lavapipe); MENUNGGU uji visual di Windows.
- **2026-12-30** — **Kamus API terverifikasi (wgpu 31.0.1 + windows 0.62.2)** — hasil probe compiler, JANGANprobe ulang: `queue.write_texture(TexelCopyTextureInfo{texture,mip_level,origin,aspect}, data, TexelCopyBufferLayout{offset,bytes_per_row,rows_per_image}, Extent3d)` — struct TexelCopy* diterima BY VALUE (bukan &), terverifikasi build; `TextureDescriptor` butuh field `texture_binding_view_dimension: None`; `PipelineLayoutDescriptor.bind_group_layouts: &[Option<&BGL>]`; `COLORREF` ada di `Win32::Foundation` (bukan Gdi); `DrawTextW(hdc, &mut [u16], *mut RECT, DRAW_TEXT_FORMAT)` (tanpa panjang); `CreateFontW` flag italic/underline/strike = u32 (0), pitchAndFamily = u32 (0); `CreateDIBSection(Some(hdc), *const BITMAPINFO, DIB_USAGE, *mut *mut c_void, Option<HANDLE>, u32) → Result<HBITMAP>`; `InvalidateRect(Some(hwnd), None, bool)`. Status increment 3: probe tutup, MENUNGGU build final.
- **2026-12-30** — **Increment 3: teks shell (ADR 0009).** Modul baru `src/ui/font.rs` (`FontRaster`): DrawTextW Segoe UI putih-di-hitam via DIB section 32bpp → kanal R = mask alpha → tekstur wgpu R8Unorm + bind group cache `(string, tinggi)`. Pipeline teks kedua di `Renderer` (`vs_text`/`fs_text`, tint per-vertex, encode sRGB sama). `Shell::draw(pass, url_text)` sekarang menggambar glyph ←/→/≡ di tombol + URL tab (atau url_buffer saat edit) di dalam URL bar. `Window::render` kirim teks. GDI = gdi32 bukan COM → I4 utuh; tanpa crate baru (R5). Status: MENUNGGU build — signature GDI windows 0.62 (CreateFontW/SelectObject/CreateDIBSection/DrawTextW/GetDC) ditulis daribest-guess; bila E0061/E0308 di font.rs, tembakannya lokal di `FontRaster::rasterize`. Verifikasi visual: URL terbaca di bar + panah tombol + ≡ menu.
- **2026-12-30** — **Fix warna pudar (sRGB dobel):** surface D3D12 default srgb; palette ditulis apa adanya lalu GPU encode ulang → toolbar gelap jadi abu-abu. Fix: fs_main encode `pow(c, 2.2)` ke linear. Compile note windows 0.62: `InvalidateRect` ada di `Win32::Graphics::Gdi`, signature `(Option<HWND>, Option<*const RECT>, bool)` — bukan HWND telanjang. Menunggu verifikasi visual + klarifikasi user soal "masih kosong": klik URL bar harusnya biru; kalau yang dimaksud teks URL tak terlihat = gap renderer font (increment berikut).
- **2026-12-30** — **M1.4 toolbar interaktif (increment 2).** Terverifikasi build + visual: shell TERGAMBAR (fix encoder sukses). Sekarang: `Shell::hit_test` + `WM_LBUTTONDOWN` → Back/Forward (`mesin.back/forward`), URL bar → mode edit (`shell.is_editing()` guard di WM_CHAR/WM_KEYDOWN; Enter=navigasi+focus kembali ke view, Esc= batal? — Esc BELUM diwire, WM_KEYDOWN hanya Enter/Backspace); `Ev::Nav` → `shell.set_enabled` (tombol redup saat mati) + InvalidateRect (render on-demand); `WM_NCHITTEST` mengecualikan region shell → HTCLIENT supaya klik tidak tertelan caption. Status: MENUNGGU build + uji klik (back/forward, klik URL bar → warna biru fokus → Enter). Catatan terbuka: teks URL belum digambar (butuh renderer font — jangan pakai egui/font crate tanpa ADR, R5); tombol Menu belum ada adegan; Esc saat edit belum.
- **2026-12-30** — **UI shell kosong: ROOT CAUSE = urutan submit encoder.** `Renderer::render()` membuat encoder + `queue.submit()` sendiri, dan dipanggil SEBELUM encoder clear milik window → shell tergambar dulu, lalu `LoadOp::Clear` menimpanya → layar selalu polos. Fix: renderer hanya `draw(&mut RenderPass)`; `Window::render()` satu encoder/satu pass (clear → `shell.draw` → submit → present). Sekalian: format pipeline ikut `config.format` surface (bukan hardcode Bgra8UnormSrgb); `Shell` pegang ukuran (set_size dari create + WM_SIZE, px fisik + dpi), layout toolbar px dengan SHELL_TOP_LOGIS=88, konversi px→clip di `Rect::to_clip_vertices` (pakai `Layout`); `Shell::new` dirapikan (tidak ada move-out renderer). Status: MENUNGGU build `build.ps1 -Test` + verifikasi visual (toolbar gelap + 3 kotak tombol + url bar di strip atas). Suspek berikutnya bila masih kosong: cek log validasi wgpu (format pass/vertex buffer) di output stderr.
- **2024-05-20** — Integrated `Shell` into `Window` lifecycle. Fixed `wgpu v31` API mismatches (PipelineDescriptor, VertexState). Added `bytemuck` dependency. Verified renderer pipeline with a test toolbar quad.
- **2026-12-29** — jejak round 2 dianalisis: EXCEPTION 33ms setelah
  `NavigationStarting keluar` (handler kita aman semua) → crash di dalam
  runtime WebView2 ATAU jalur wgpu. Nilai 0x7551f1b0 ternyata SETENGAH
  POINTER EXCEPTION_RECORD (argumen filter = EXCEPTION_POINTERS* 8 byte) —
  pembacaan kode salah. Round 3: baca `ExceptionCode` benar (via record) +
  `rec=` + `tid=` (GetCurrentThreadId via extern kernel32); `WM_PAINT
  masuk/keluar` (window.rs); `msg: hwnd lain (msg 0x...)` (loop app) untuk
  pesan ke non-Dreamy window. Kaidah baca log round 3: baris TERAKHIR sebelum
  EXCEPTION = `WM_PAINT masuk` → jalur wgpu; = `hwnd lain` → runtime
  WebView2; = `ev: X` → proses event kita.
- **2026-12-29** — **M1 Visual Shell Research**: Build lolos dengan navigasi keyboard. Menghadapi konflik versi `egui-wgpu` vs `wgpu 31`. Strategi: Mencari versi kompatibel atau beralih ke custom minimal renderer (Plan B) untuk menjaga stabilitas core (R5). Status: Riset renderer visual.
- **2026-12-29** — **ROOT CAUSE CRASH SUNYI FOUND (WER)**: `0xc0000005 in
  dreamy.exe`, dump di %LOCALAPPDATA%\CrashDumps. Pelaku: loop pesan App
  menderef `GWLP_USERDATA`HWND apa pun asalkan != 0 — padahal runtime
  WebView2 membuat jendelanya sendiri di thread UI ini dan memakai
  GWLP_USERDATA untuk pointer COM internalnya; satu msg 0x401 asing →
  deref sebagai `*mut Window` → AV. FIX (app.rs): deref hanya jika pointer
  terdaftar di `self.windows`; selain itu dicatat `msg: hwnd asing userdata`.
  Verifikasi user: build + jalankan, bing harus TETAP tampil tanpa crash.
  Setelah terverifikasi: rotate semua entri round 1–3 + patch diagnostik
  (jejak.log, filter exception, handler log) boleh dicabut sebagian.
- **2026-12-29** — jejak round 3 HASIL: crash TANPA baris EXCEPTION (filter
  terbukti hidup di round 2) & tanpa WM_DESTROY → kematian melewati top-level
  filter: suspect #1 fail-fast ntdll 0xC0000409 (heap corruption / fastfail,
  cocok dengan teori reentransi `&mut *this`), suspect #2 ExitProcess dari
  luar. Log berhenti tepat setelah deretan msg 0x401 (WM_USER+1, internal
  WebView2 child window). NEXT: baca Event Log Application (WER) user —
  `Get-WinEvent ... -match Dreamy` → exception code resmi; opsional
  LocalDumps HKCU → %LOCALAPPDATA%\CrashDumps. Tanpa patch kode baru.
- **2026-12-29** — jejak round 2 HASIL: crash tertangkap filter, TAPI nilai
  `0x7551f1b0` = bug baca (DWORD pertama argumen = setengah pointer
  EXCEPTION_RECORD*, bukan kode). Source sudah fix deref (rec = *pointers,
  code = *rec) + tambah ExceptionAddress (@16) + nama modul via
  GetModuleHandleExW/GetModuleFileNameW (extern kernel32). Menunggu build +
  run round 3: satu baris `EXCEPTION: code=0x... at 0x... in X.dll` = vonis.
- **2026-12-29** — link fix final: `GetExceptionCode` TIDAK di-forward
  kernel32 (LNK2019) → dipangkas; kode exception dibaca langsung dari argumen
  filter (`EXCEPTION_POINTERS` → DWORD pertama). Sisa: hanya
  `SetUnhandledExceptionFilter` yang dideklarasikan via kernel32. Work log
  lama resmi dilebur; log ini satu-satunya sumber catch-up (R12). Menunggu:
  build lolos → jalankan → jejak.log round 2.
- **2026-12-29** — R12 "Context continuity" resmi di AGENTS.md; Work log Jarpis
> (sesi jendela biru) di-merge ke log ini: bug jendela biru `#0D2645` solved —
> cause `ViewReady(Ok)` tak pernah match `tab_with_view` (view baru di-set di
> dalam attach) → fix window.rs: `attach(id as usize, id)` langsung. Open item:
> `ViewReady(Err)` belum `cancel_view()` → tab macet; bug WM_SIZE tukar
> w/h; crash sunyi masih terbuka (menunggu jejak.log round 2; build dulu
> dengan build.ps1 -Test — fix compile round 2b sudah masuk).
- **2026-12-29** — round 2b (fix compile): `SetUnhandledExceptionFilter`/
  `GetExceptionCode` tidak ada di feature crate windows 0.62 → dideklarasikan
  manual `extern "system"` di app.rs (diagnostik sementara; link akhir
  kernel32 — lihat entri teratas). `log`+`exe_dir` pindah ke
  crate root (`main.rs`, `pub(crate)`) supaya engine tidak bergantung pada
  app (layering); app.rs/window.rs/webview2.rs pakai `crate::log`.
- **2026-12-29** — jejak.log round 1: berhenti di `ev: Loading(0)`, tanpa
  `PANIC:` dan tanpa `WM_DESTROY` → crash = exception native di pump COM
  WebView2 saat load (bukan panic Rust, bukan close native). Patch round 2:
  `SetUnhandledExceptionFilter` di app.rs (catat kode exception; butuh
  `Win32_System_Threading` — sudah ada) + log masuk/keluar semua handler COM
  di webview2.rs (SourceChanged dkk. kini baca string/flag SEBELUM push,
  hindari argumen sementara saat events push). Menunggu jejak.log round 2:
  baris `handler: X masuk` terakhir tanpa `keluar` = pelaku; `EXCEPTION: 0x...`
  = jenis crash. Suspek: reentransi `&mut *this` saat handler fire di dalam
  `go()`/`focus()` (aliasing), atau AV di WebView2 internal.
- **2026-12-29** — Bing render TAPI jendela tertutup sendiri beberapa detik
  setelah load. Diagnosis: panic=abort + windows subsystem = crash sunyi
  (eprintln tak terlihat). Patch diagnostik: `app::log` (breadcrumb file
  `data\mesin\jejak.log`) + panic hook di `App::run`; log di `WM_DESTROY`,
  `start_engine`, `new_view`, dan tiap `Ev` (`Ev` kini `#[derive(Debug)]`).
  Menunggu jejak.log dari user untuk memastikan: `PANIC:` vs `WM_DESTROY`
  vs `ev: Crash`. Curiga utama: panic di jalur event WebView2 pasca-load.
  Catatan samping (belum diubah): `WM_SIZE` di window.rs menukar width/height
  (LOWORD=width, HIWORD=height) — kandidat bug visual saat resize.
- **2026-12-29** — M1.2: engine WebView2 bind (env async → `EnvReady` →
  `ensure_view` → `ViewReady` → `attach`); user mengonfirmasi bing.com tampil.

## Data layout

See docs/ARCHITECTURE.md → "Data layout".

## Key invariants

- **I1** profile state is per-window — no global "active profile"
- **I2** exactly one live engine environment per profile (LRU 1)
- **I3** sleep: `excluded → active | grace(5m) | audible | webRTC → suspend → discard`
- **I4** no COM outside `src/engine/`
- **I5** deferred actions are tagged `(window_id, tab_id)` and dropped if the target is gone
- **2026-12-30** — Fixed "empty top bar" issue: Adjusted wgpu clip space coordinates in `Shell` to properly position the toolbar at the top. Changed global `CLEAR` color to Deep Dark Grey (#141414) for consistency.
