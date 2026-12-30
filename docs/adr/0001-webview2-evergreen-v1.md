# ADR 0001 — WebView2 (Evergreen) as the v1 engine

Status: Accepted

## Context
Dreamy must offer full web compatibility and extension support at v1 while
staying as light as Madify. An in-house Rust engine is a multi-year effort and
would forfeit web compatibility at launch.

## Decision
v1 renders web content with Microsoft WebView2, Evergreen runtime
(preinstalled on Windows 11; detect and prompt otherwise). The engine sits
behind the `Mesin` trait (src/engine/mesin.rs) so an in-house engine can
replace it later without touching src/app/ or src/ui/.

## Consequences
- One environment per profile = one user-data dir (profiles/{nama}/mesin).
- Runtime is system-installed, shared with Edge — not bundled.
- Evergreen drift: pin a minimum runtime version, smoke-test in CI.
- COM confined to src/engine/ (invariant I4).
