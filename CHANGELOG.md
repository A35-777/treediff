# Changelog

All notable changes to this project will be documented in this file.

## [0.1.0] - 2026-12-01

### Added
- **Core (`treediff-core`)**: Contiguous arena CST/AST (`NodeId` `u32` indices), contiguous UTF-8 `StringInterner`, iterative post-order dual Merkle fingerprints (`exact_hash`, `alpha_hash`) + 64-bit `sim_sketch`, `MatchConfidence` / `AmbiguityRecord`, and verified lossless byte reconstruction (`apply_text_edits`, `verify_reconstruction`).
- **Languages (`treediff-lang`)**: 17 statically compiled Tree-sitter grammars (`rust`, `python`, `javascript`, `typescript`, `tsx`, `go`, `c`, `cpp`, `java`, `json`, `toml`, `yaml`, `html`, `css`, `bash`, `ruby`, `zig`), structured multi-line `ERROR` recovery, and balanced-delimiter fallback parser (`structural-fallback`).
- **Matcher (`treediff-match`)**: 5-phase hybrid matcher combining O(N) root/prefix pruning, height-ordered lazy Merkle top-down matching, context-scored duplicate disambiguation, `alpha_hash` rename/move discovery, $O(K \log K)$ LIS move detection across all containers, adaptive $O(N \log N)$ LSH-anchored alignment for monoliths, and ExtractFunction heuristic detection.
- **Repository (`treediff-repo`)**: Parallel directory and Git revision diffing with cross-file move & rename detection.
- **Render & CLI (`treediff-render`, `treediff-cli`)**: `inline`, `side-by-side`, `unified`, `summary`, `json` (`schema_version: "1.0"`), and `patch` formats, `--git`, 7-arg `GIT_EXTERNAL_DIFF`, `--batch` JSONL, `.treediff.json`, `--verify`, and `--exit-code`.
- **FFI & Bindings (`treediff-ffi`, `bindings/python`)**: C-ABI shared library (`treediff_ffi`) and Python wrapper (`treediff_py`).
- **Benchmarks & Website (`benches/`, `website/`)**: Reproducible benchmark suite vs Difftastic, Diffmantic, Diffsitter, and GumTree, plus static product website and documentation.
