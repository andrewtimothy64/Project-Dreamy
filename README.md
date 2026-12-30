# Dreamy

A lightweight, privacy-focused web browser for Windows 10/11, written in Rust.

Dreamy uses a native Rust shell rendered with `wgpu` (GPU-composited UI) and the
Microsoft WebView2 runtime (Evergreen, Chromium) for web content. One process,
a small footprint, and the privacy features of a modern browser:

- Ad & tracker blocking (EasyList / EasyPrivacy based)
- Encrypted DNS (DoH, multiple providers)
- Multi-profile with isolated engines + guest mode
- Multi-window in a single process
- Automatic tab hibernation (suspend → discard) with never-sleep exceptions
- Themes + AMOLED mode

> **Status:** early development. Milestones live in [ROADMAP.md](ROADMAP.md).

## Getting started (contributors)

1. Read [bookmark.md](bookmark.md) — the code map; you rarely need to read every file.
2. Read [AGENTS.md](AGENTS.md) — working rules (binding for AI assistants too).
3. Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — design and invariants.

## Build

- Rust stable, MSVC toolchain, 64-bit Windows
- WebView2 Evergreen Runtime (preinstalled on Windows 11)

```powershell
.\build.ps1 -Test
```

Writes `Dreamy.exe` to `dist\` (script is a placeholder until M0 lands).

## License

MIT — see [LICENSE](LICENSE).
