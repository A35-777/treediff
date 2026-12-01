# Contributing to Treediff

Thank you for your interest in contributing!

## Development Setup

Ensure Rust (1.85+ / edition 2024) and a C/C++ compiler (`gcc`/`clang` or MSVC) are available.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Guidelines
- Never break the lossless byte reconstruction invariant (`verify_reconstruction`).
- Every new language or matching heuristic must include unit and golden fixture tests.
- Benchmark performance claims using `benches/runner.py` and include raw measurements.
- Keep `unsafe` confined to `treediff-ffi` with documented safety invariants.
