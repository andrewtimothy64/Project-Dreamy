# ADR 0004 — Profile state is per-window; LRU 1 engine

Status: Accepted

## Context
Multi-window (M6) plus per-profile isolated engines (cookies / logins / cache)
require a clear owner of "which profile am I browsing as".

## Decision
- `ProfileId` is a field of `Window`, not global app state. "Active profile"
  exists only as the startup default (I1).
- One live `Mesin` environment per profile, LRU capacity 1: switching drops
  the previous environment (flush first) and creates the target on demand (I2).
- Rename/delete a profile: first move all its windows to the default profile,
  drop the environment, then move/delete the folder (WebView2 locks it).
- Guest mode = environment on a temp dir, no history/bookmark writes, dir
  deleted after the environment is dropped.

## Consequences
- Profile switch costs ~1 s (environment creation) — accepted.
- LRU 2 (two live environments) is possible later if switch latency becomes
  a complaint; requires an ADR.
