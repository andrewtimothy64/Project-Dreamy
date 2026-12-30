# ADR 0003 — Global tab sleep policy

Status: Accepted

## Context
Target user runs 100+ tabs across two profiles (Grafana / Confluent / Teams +
personal). Running all of them live needs 13–35 GB. Chrome/Brave solve the
same problem with automatic discarding; Dreamy needs parity, surfaced via the
fire meter.

## Decision
One global policy, no per-site configuration by default:

```
if excluded (tab flag OR site in profile's never-tidur.json): never sleep
elif active tab OR grace < 5 min OR audible media OR active WebRTC: never sleep
else: SUSPEND (freeze JS/timers/WebSockets) → DISCARD (release renderer)
```

- "Audible" = un-muted media playback or running AudioContext, reported by an
  injected audit script via PostWebMessageAsJson (WebView2 has no native
  audio-state API).
- Exclusions: per-tab (temporary, dies with the tab) + per-site (persistent,
  per-profile).
- Sites that break on resume go into a "broken-sites" allow-list.

## Consequences
- Discarded tabs reload (2–10 s on heavy SPAs); UI shows a dormant icon and a
  load state.
- In-page unsaved state is lost on discard — accepted (same as Chrome).
- Acceptance (M5): 125-tab / 2-profile scenario stays under 4 GB.
