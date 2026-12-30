# ADR 0006 — Object-oriented style in Rust

Status: Accepted

## Context
Dreamy is a public repo; most contributors think in classes. Deep Rust
idioms (lifetimes, free-function composition) are a comprehension barrier
for first-time contributors.

## Decision
Write Rust in an explicit OOP style (rule R1):
- one primary struct per file; the struct is the "class"
- state in private fields, exposed only through the struct's public API
- behavior as methods on the owning struct (`tab.navigate()`)
- polymorphism only through traits (`Mesin` today; anything else needs an ADR)
- `App` is the root object; everything is owned down the tree — no global or
  static mutable state
- free functions only for pure helpers (parsing, math), with unit tests

## Consequences
- Code is less "Rust-idiomatic" in places — accepted deliberately for
  contributor onboarding.
- No macro tricks that obscure object boundaries.
