# ROADMAP — Dreamy

Status: `[ ]` planned · `[~]` in progress · `[x]` done.
Current milestone = first `[~]`. Do not build out of sequence without an ADR.

## v1.0

- [x] **M0 — Repo & skeleton** (week 1)
      wgpu window renders (wave-blue clear color, on-demand); `Mesin` trait +
      module tree in place.
      Acceptance: window opens < 300 ms; idle RAM < 80 MB.
      Status: verified (window live; pipeline window → surface → render →
      present works; multi-GPU adapter walk per ADR 0007).
- [x] **M1 — Shell + first tab** (weeks 2–4) — **closed by decision, pending tester verification**
      Frameless window, tab strip, toolbar, address bar; WebView2 embedded;
      navigation, back/forward, resize, per-monitor DPI.
      Acceptance: browse the web. Compositing smoothness is the top project
      risk — this milestone exists to validate it first.
      Status: WebView2 embedded ✅, Frameless ✅, Keyboard Nav ✅, Resize/Min/Max ✅ (verified laptop), address-bar editing + Ctrl+L/Alt+D/F6 + clipboard ✅ (manual 1–6, owner laptop). Loading indicator + DPI `set_size` fix shipped but **not yet built/tested**. DPI cross-monitor and compositing smoothness remain open — see tester checklist below; a failure there reopens M1.
      Tester verification (pending — record machine, GPU/driver, Windows build, monitor DPIs, and `build.ps1 -Test` result):
      1. **Build & smoke (any machine):** `build.ps1 -Test` passes; window opens to NTP with correct clock/greeting/date; shortcuts work.
      2. **Loading bar:** navigate to a slow/heavy page — blue 3px bar appears at the bottom edge of the strip during load and disappears on completion; it must not stick after a failed navigation, back, or reload.
      3. **Regression re-run (owner-verified 1–6, ideally on a second machine):** Ctrl+L / Alt+D / F6 from a page; click/drag/double-click in the address bar; Ctrl+←/→, Ctrl+Backspace/Delete; Ctrl+C/X/V; menu (Reload/Home) and caption min/max/close.
      4. **DPI cross-monitor (needs 2 real monitors at different scale, e.g. 100% vs 150%):** drag the window between them — strip rescales, URL pill and caption glyphs are not clipped/stretched, WebView2 bounds start exactly below the strip (no overlap/gap), maximize/restore glyph syncs, no crash on the move.
      5. **Compositing / Visual Shell (top risk — observe, do not fix by guessing):** drag-resize, scroll a heavy page, and type in the URL bar — note tearing, flicker, or the WebView2 covering the strip. Record perceived smoothness vs Brave/Madify, idle RAM (M0 target < 80 MB), and whether RAM grows across many distinct URLs (`FontRaster` cache has no eviction yet; `present_mode` is still the surface default). Subjective/performance notes here are M1 follow-ups, not blockers for M2 unless they break browsing.
      Rule: failure in 1–4 reopens M1 (`[~]`) before M2 work merges; item 5 findings are logged as follow-ups.
- [~] **M2 — Tabs** (weeks 5–7)
      Multi-tab, middle-click, pinned, close/reopen, favicon, title.
      Status: increment 1 (core) verified on laptop (new tab + `×` close; rest pending). Increment 2 (pinned) shipped — 40px pinned tabs at the left, double-click / Ctrl+Shift+P toggle, reorder, middle-click protected. Close-tab visibility bug fixed (`show_active` bypasses the `activate` same-index guard). Pending `build.ps1 -Test` + manual check of pinned and close-right-tab cases. Remaining: favicon (needs a design call: `FaviconChanged` + icon decode without a new image crate, R5).
- [ ] **M3 — Privacy core** (weeks 6–8, parallel)
      Ad/tracker blocking, DoH, HTTPS-first, guest mode.
      Acceptance: clean YouTube/Spotify/news pages; DoH verified on the wire.
- [ ] **M4 — Profiles** (weeks 8–10)
      Registry + one-time migration, per-profile engine (LRU 1), welcome
      picker, guest mode, address-bar profile command, create/rename/delete.
      Acceptance: two profiles hold different logins across restart;
      rename/delete safe while windows are open.
- [ ] **M5 — Sleep policy** (weeks 10–12)
      Injected audit script (audible / WebRTC / dirty form), suspend → discard
      state machine, never-sleep (tab + site), fire meter.
      Acceptance: 125-tab / 2-profile scenario stays under 4 GB.
- [ ] **M6 — Multi-window** (weeks 12–14)
      WindowManager, per-window state/queues, Ctrl+Shift+M, per-window shortcuts.
      Acceptance: two windows on different profiles; no cross-window state leaks.
- [ ] **M7 — Feature parity with Madify 1.2.3** (weeks 12–16, parallel)
      Downloads, bookmarks (bar + page), history, encrypted passwords,
      themes + AMOLED, i18n, settings UI, shortcuts, self-update, portable
      mode, import (Chrome / Brave / Madify).
- [ ] **M8 — Release** (weeks 16–18)
      Installer (silent, winget, MSIX), AV false-positive playbook, beta, **v1.0**.

## v1.1 (parallel track — never blocks v1.0)

- [ ] **X1 — Extensions** (ADR 0005)
      Load from `.crx` and from folder, toolbar pinning, management.
      Port baseline: Madify's crx.rs / ext.rs (MIT).

## Backlog

- In-house engine behind `Mesin` — multi-year (ADR 0001).
- Per-site zoom, reader mode, media download, page translation (ported from
  Madify; order TBD).
- macOS / Linux — out of scope until v1.x is stable.
