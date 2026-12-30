# Dreamy — Architecture

## Layers (one-way dependency: top → bottom)

1. **Shell** `src/ui/` — wgpu immediate-mode renderer. Scenes: welcome picker,
   tabs, toolbar, address bar, menus, settings, home, downloads, bookmarks.
   No COM, no network.
2. **Core** `src/app/` — browser state machine. `App` is the root object; owns
   the `Window` list, engine cache, profile registry, settings. All Win32
   messages route by HWND to the owning `Window`. Engine callbacks arrive
   tagged `(window_id, tab_id)` and are queued per window (I5).
3. **Engine** `src/engine/` — `Mesin` trait + implementations. All COM/FFI is
   confined here (I4).

## Objects

| Object | File | Owns |
|---|---|---|
| `App` | app/mod.rs → app/app.rs | windows, engine cache (LRU 1), registry, settings, loop |
| `Window` | app/window.rs | hwnd, profile id, tabs, active tab, event queue |
| `Tab` | app/tab.rs | view, url, title, sleep tier, audible, excluded |
| `SleepPolicy` | app/policy.rs | tier transitions, exclusion evaluation |
| `ProfileRegistry` | app/profiles.rs | profiles.json, folder ops, migration |
| `Mesin` (trait) | engine/mesin.rs | create / new_view / suspend / discard / flush |

## Invariants (violating any of these is a bug)

- **I1** Profile state is per-window — no global "active profile".
- **I2** Exactly one live engine environment per profile (LRU = 1).
  Inactive environments are flushed and dropped; recreated on demand.
- **I3** Sleep policy is global:
  `excluded → active | grace(5 min) | audible | webRTC → suspend → discard`.
- **I4** COM types never leave `src/engine/`.
- **I5** Deferred actions carry `(window_id, tab_id)` and are dropped when the
  target window/tab no longer exists.

## Data layout

```
data/                        (portable mode: next to the exe)
  settings.json              global: theme, language, shortcuts, show_picker
  profiles.json              registry: name, color, last_used
  profiles/
    {nama}/
      mesin/                 WebView2 user-data dir (cookies, logins, cache)
      riwayat-{nama}.json
      bookmark-{nama}.json
      kata-sandi-{nama}.json
      never-tidur.json       site exclusions (persistent never-sleep)
```

## Resource budget (target: 8 GB RAM, iGPU — R6)

- Idle, one window, one tab: < 400 MB
- 125 tabs / 2 profiles steady state (M5 acceptance): < 4 GB
- wgpu: single shared device, D3D12 backend, no MSAA
- WebView2: Evergreen runtime, minimum version pinned (R7)
