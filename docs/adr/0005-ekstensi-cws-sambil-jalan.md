# ADR 0005 — Chrome Web Store extensions: parallel track

Status: Accepted

## Context
Extension support (CWS `.crx` + local folders) is the most expensive item on
the Madify-parity list and is not required for v1.0's privacy promise.

## Decision
Extensions ship in v1.1 (milestone X1) on a parallel track that never blocks
v1.0. Port baseline: Madify's crx.rs / ext.rs (MIT).

## Consequences
- v1.0 has no extension API; the toolbar keeps the extension slot hidden.
- Any extension surface added to the `Mesin` trait requires a new ADR (R3).
