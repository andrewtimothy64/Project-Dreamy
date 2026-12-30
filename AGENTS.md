# AGENTS.md — working rules

Binding for every AI assistant session (and human) working in this repo.
If context was reset or a different AI takes over: **this file + bookmark.md +
docs/ARCHITECTURE.md + docs/adr/ are the source of truth.** Do not re-derive
decisions that already have an ADR.

## What Dreamy is

A privacy browser for Windows 10/11 x64. Native Rust shell rendered with wgpu;
web content rendered by Microsoft WebView2 (Evergreen) in v1. A future in-house
engine replaces WebView2 behind the same `Mesin` trait — never design around
WebView2 details outside `src/engine/`.

## Architecture (do not deviate)

Three layers, one-way dependency (outer → inner):

1. `src/ui/` — wgpu immediate-mode shell (tabs, toolbar, menus, settings, home). No COM, no network.
2. `src/app/` — browser core: `App` / `Window` / `Tab` / profiles / sleep policy. Owns all state.
3. `src/engine/` — `Mesin` trait + implementations. All COM/FFI lives here and nowhere else.

Invariants I1–I5 are defined in docs/ARCHITECTURE.md. Violating one is a bug.

## Rules

- **R1 — OOP style.** One primary struct per file (struct = "class"). State in
  private fields, exposed only through the struct's public API. Behavior as
  methods on the owning struct (`tab.navigate()`, not `navigate_tab(&tab)`).
  Polymorphism only through traits (`Mesin` today; anything else needs an ADR).
  `App` is the root object; everything is owned down the tree. No global or
  static mutable state. Free functions only for pure helpers, with unit tests.
- **R2 — Minimal comments.** No "what" comments. Only "why" when non-obvious.
  Public API doc-comments are the exception.
- **R3 — No collision with the existing base.** Extend, never restructure.
  Any structural change (new module, moved boundary, new trait, removed API)
  requires a new file in `docs/adr/` in the same commit.
- **R4 — bookmark.md is the code map.** Any commit that changes program flow
  MUST update bookmark.md in the same commit.
- **R5 — Dependencies.** No new crate without an ADR justifying it. Approved
  set: serde, serde_json, webview2-com, windows, wgpu, raw-window-handle
  (ADR 0007).
- **R6 — Target machine.** Windows 10/11 x64, 8 GB RAM, integrated GPU.
  wgpu: single shared device, D3D12 backend, no MSAA.
- **R7 — WebView2 is Evergreen.** Never bundle a fixed-version runtime.
  Pin a minimum runtime version and smoke-test against it in CI.
- **R8 — Profiles.** Profile state is per-window (I1). One live engine
  environment per profile, LRU = 1 (I2). See ADR 0004.
- **R9 — Sleep policy is global** (ADR 0003):
  `excluded → active | grace(5 min) | audible | webRTC → suspend → discard`.
  No per-site configuration by default; exceptions are never-sleep only.
- **R10 — i18n.** All UI strings go through the i18n module with keys.
  No hardcoded literals in UI code.
- **R11 — Tests.** Pure logic (policy, profiles, store, net) must have unit
  tests. UI/shell is tested manually per ROADMAP acceptance criteria.
- **R12 — Context continuity.** Every AI session MUST read `bookmark.md`
  (program flow + newest **Session log** entries) before touching code, and
  MUST append 1–3 Session log lines after finishing work (what changed,
  current status, next suspect if debugging is open). The Session log is
  newest-first; rotate out entries that are closed. This is the recovery path
  when the user clears context, compacts, or hands over to a different AI —
  do not re-read the whole project if bookmark.md answers the question.

## Workflow for AI sessions

1. Read bookmark.md first (flow map + Session log, newest entries), then only
   the module(s) you must touch. After finishing, write your Session log entry
   (R12).
2. Check ROADMAP.md for the current milestone; do not build out of sequence
   without a note in the commit.
3. Small commits: one behavior each, with tests where applicable, with the
   bookmark.md sync (R4).
4. When in doubt about a past decision, read `docs/adr/NNNN-*.md` — accepted
   ADRs are final unless superseded by a newer one.
5. Never close, rewrite, or "modernize" code outside the current task's scope.

## Non-goals for v1.0

Chrome Web Store extensions (parallel track X1, ADR 0005), in-house engine,
non-Windows platforms.

## Build & test

```powershell
.\build.ps1 -Test    # cargo test --release + cargo build --release -> dist\Dreamy.exe
```
