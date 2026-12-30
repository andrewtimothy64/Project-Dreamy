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
- [~] **M1 — Shell + first tab** (weeks 2–4)
      Frameless window, tab strip, toolbar, address bar; WebView2 embedded;
      navigation, back/forward, resize, per-monitor DPI.
      Acceptance: browse the web. Compositing smoothness is the top project
      risk — this milestone exists to validate it first.
      Status: WebView2 embedded ✅, Frameless ✅, Keyboard Nav ✅, Visual Shell ⏳.
- [ ] **M2 — Tabs** (weeks 5–7)
      Multi-tab, middle-click, pinned, close/reopen, favicon, title.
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
