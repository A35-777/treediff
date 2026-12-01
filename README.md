<div align="center">

# Treediff

**Next-generation structural code intelligence and AST diff engine in Rust.**

[![CI](https://github.com/A35-777/treediff/actions/workflows/ci.yml/badge.svg)](https://github.com/A35-777/treediff/actions/workflows/ci.yml)
[![Release](https://github.com/A35-777/treediff/actions/workflows/release.yml/badge.svg)](https://github.com/A35-777/treediff/actions/workflows/release.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE)

[Live Interactive Website](https://a35-777.github.io/treediff/) · [Architecture](docs/ARCHITECTURE.md) · [Algorithms](docs/ALGORITHMS.md) · [Benchmarks](benches/results/REPORT.md) · [Naming Audit](docs/NAMING_AND_BRAND.md)

</div>

---

Treediff goes beyond line-based text diffs and first-generation syntax diffs by combining a cache-friendly arena CST, dual exact/alpha Merkle fingerprints, $O(K \log K)$ LIS move detection, symbol rename inference, cross-file relocation tracking, error-tolerant partial AST recovery, and **byte-for-byte verified edit scripts**.

> **Registry Naming Note:** `treediff` is used provisionally for this repository and CLI. A registry audit ([docs/NAMING_AND_BRAND.md](docs/NAMING_AND_BRAND.md)) found that `treediff` is already claimed on `crates.io` (`Byron/treediff-rs`) and `npm`. Before publishing to package registries, the collision-free release identity is **`dendrodiff`** (or `treediff-engine`), while workspace crates remain collision-free (`treediff-core`, `treediff-lang`, `treediff-match`, `treediff-repo`, `treediff-render`, `treediff-ffi`, `treediff-cli`).

---

## Architecture Pipeline

```mermaid
flowchart LR
    Src["Left & Right Source / Dir / Git Rev"] --> Lang["treediff-lang<br/>17 Tree-sitter Grammars + Error Recovery + Fallback"]
    Lang --> Arena["treediff-core<br/>Arena CST + StringInterner + exact/alpha Merkle + sim_sketch"]
    Arena --> Match["treediff-match<br/>5-Phase Hybrid Matcher + O(N log N) Monolith LSH"]
    Match --> Verify["Lossless Byte Patch<br/>verify_reconstruction()"]
    Match --> Repo["treediff-repo<br/>Parallel Dir/Git + Cross-File Move Detection"]
    Verify --> Out["treediff-render / CLI / FFI<br/>Inline · Side-by-Side · Unified · JSON v1.0 · Python"]
    Repo --> Out
```

---

## Key Capabilities

- **Arena CST + Dual Merkle Hashing (`treediff-core`)**: Contiguous `Vec<AstNode>` with `u32` indices, single-buffer `StringInterner`, `exact_hash`, alpha-renamed `alpha_hash` (structure modulo identifiers/literals), and 64-bit `sim_sketch` for $O(1)$ approximate subtree similarity.
- **5-Phase Adaptive Hybrid Matching (`treediff-match`)**:
  - **Phase 0**: $O(N)$ identical-root shortcut & top-level prefix/suffix pruning.
  - **Phase 1**: Height-ordered lazy Merkle top-down matching + context-scored duplicate disambiguation (`AmbiguityRecord`).
  - **Phase 2**: `alpha_hash` rename & move discovery + SimHash/dice fuzzy declaration alignment.
  - **Phase 3**: Adaptive sequence refinement — Patience/Myers for standard blocks, switching automatically to $O(N \log N)$ hash-anchored LIS + bounded alignment on monoliths ($L \times R > 250{,}000$).
  - **Phase 4**: $O(K \log K)$ Longest Increasing Subsequence move detection across files, classes, and modules.
  - **Phase 5**: Semantic edit operations (`Move`, `RenameSymbol`, `ExtractFunction`, `Update`, `Insert`, `Delete`) + lossless `TextEdit` generation verified byte-for-byte.
- **17 Native Languages + Structural Fallback (`treediff-lang`)**:
  Rust, Python, JavaScript, TypeScript, TSX, Go, C, C++, Java, JSON, TOML, YAML, HTML, CSS, Bash, Ruby, Zig — plus a balanced-delimiter/statement fallback parser (`structural-fallback`) for SQL, Kotlin, Markdown, and other formats. Multi-line `ERROR` spans are recovered into structured subtrees rather than falling back to line diff.
- **Repository & Git Intelligence (`treediff-repo`)**: Parallel directory and Git revision diffing (`rayon`) with **cross-file function/class move detection**.
- **Outputs & Bindings (`treediff-render`, `treediff-cli`, `treediff-ffi`, `bindings/python`)**:
  `inline`, `side-by-side`, `unified`, `summary`, `json` (`schema_version: "1.0"`), and `patch` formats; `GIT_EXTERNAL_DIFF` 7-arg protocol; `--batch` JSONL; `.treediff.json`; C-ABI shared library (`treediff_ffi`) and Python wrapper (`treediff_py`).

---

## Installation & Quick Start

```sh
git clone https://github.com/A35-777/treediff.git
cd treediff
cargo build --release --workspace
```

### CLI Usage

```sh
# Compare two files (inline structural diff + verification)
treediff old.rs new.rs --verify

# Side-by-side or summary views
treediff old.py new.py --format side-by-side
treediff old.py new.py --format summary

# Compare directories with cross-file move detection
treediff dir_a/ dir_b/ --format summary

# Compare Git revisions or use as Git external diff driver
treediff --git HEAD~1 HEAD
GIT_EXTERNAL_DIFF=treediff git diff

# Machine-readable JSON (schema v1.0) for AI agents & IDEs
treediff a.ts b.ts --format json
```

### Python FFI Example

```python
from treediff_py import TreediffEngine

engine = TreediffEngine()
result = engine.diff(old_code, new_code, language="python")
assert result["stats"]["reconstruction_verified"]
```

---

## Measured Benchmarks (Windows 10 x86_64, AMD PRO A12-9800B, 8 GB RAM)

All results were measured with [benches/runner.py](benches/runner.py) using Win32 Job Objects for process-tree peak memory against **Difftastic `0.72.0`**, **Diffmantic `0.18.0`**, **Diffsitter `0.9.0`**, and **GumTree `4.1.0`** (Adoptium JRE 21). Full raw data: [benches/results/latest.json](benches/results/latest.json) · [benches/results/REPORT.md](benches/results/REPORT.md).

| Workload | Size | Treediff 0.1.0 | Difftastic 0.72.0 | Diffmantic 0.18.0 | Diffsitter 0.9.0 | GumTree 4.1.0 |
| :--- | ---: | :--- | :--- | :--- | :--- | :--- |
| `01_rust_move_reorder` | 904 B | **101.5 ms** / **7.2 MB** (`moves=1`) | 723.6 ms / 11.2 MB | 611.6 ms / 20.3 MB | 147.2 ms / 10.8 MB | 3304 ms / 212 MB (`moves=2`) |
| `02_python_rename_refactor` | 456 B | 250.2 ms / **7.1 MB** (`renames=5`) | 953.1 ms / 10.5 MB | 532.5 ms / 20.2 MB | **246.8 ms** / 10.7 MB | 6789 ms / 212 MB |
| `04_ts_method_move_edit` | 569 B | 154.8 ms / **7.1 MB** (`moves=1`) | 387.0 ms / 10.6 MB | 183.0 ms / 20.1 MB | **118.6 ms** / 10.8 MB | 2415 ms / 213 MB (`moves=2`) |
| `ripgrep` (`standard.rs`) | 282 KB | **256.5 ms** / **26.3 MB** | 1450.0 ms / 45.8 MB | 842.9 ms / 53.5 MB | 583.0 ms / 50.9 MB | TIMEOUT (30.7s) / 241 MB |
| `ripgrep` (`hiargs.rs`) | 132 KB | **132.6 ms** / **15.8 MB** (`moves=2`) | 1527.6 ms / 246.9 MB | 388.9 ms / 39.0 MB | 289.0 ms / 27.9 MB | 10633 ms / 239 MB (`moves=54`) |
| `scaling/rust_5000_fns` | 673 KB | **588.3 ms** / **90.2 MB** (`moves=1, renames=1`) | 3238.5 ms / 164.4 MB | 7367.7 ms / 364.2 MB | 1208.6 ms / 167.8 MB | TIMEOUT (71.2s) / 567 MB |
| `scaling/rust_12000_fns` | 1.64 MB | 1316.3 ms / 208.9 MB (`moves=1, renames=1`) | 7975.2 ms / 363.6 MB | 259.0 ms / 33.2 MB *(line fallback)* | 3170.2 ms / 334.0 MB | TIMEOUT (270.6s) / 1.27 GB |

**Honest Scope & Trade-offs:**
- On tiny `<1 KB` files, `diffsitter` achieved lower median latency in 3 of 5 cases because it performs leaf-only LCS without move/rename analysis; Treediff maintained the lowest peak memory (`~7.1 MB`) and uniquely detected symbol renames and minimal moves.
- At `12,000` functions, `diffmantic` completed in `259 ms` because its default `--line-limit 10000` aborted AST parsing and fell back to text line diffing; Treediff performed full AST, move, rename, and byte-reconstruction analysis in `1.32 s`.

---

## Documentation
- [Architecture](docs/ARCHITECTURE.md)
- [Algorithms & Invariants](docs/ALGORITHMS.md)
- [Benchmark Methodology](docs/BENCHMARK_METHODOLOGY.md) · [Benchmark Report](benches/results/REPORT.md)
- [Naming & Brand Audit](docs/NAMING_AND_BRAND.md)
- [Contributing](CONTRIBUTING.md) · [Security Policy](SECURITY.md) · [Code of Conduct](CODE_OF_CONDUCT.md) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md)

## License
Dual-licensed under [MIT OR Apache-2.0](LICENSE).
