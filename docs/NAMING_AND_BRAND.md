# Project Identity, Registry Conflict Check, and Naming Analysis

## Provisional Name: `treediff`
This project was developed under the provisional name **Treediff**. Before public release to package registries (`crates.io`, `PyPI`, `npm`) and GitHub, we performed an automated availability audit on 2026-12-01.

## Registry & Ecosystem Audit Results

| Name | `crates.io` | `PyPI` | `npm` | GitHub Repo Search | Notes |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `treediff` | **TAKEN** (HTTP 200) | Free (404) | **TAKEN** | 33 repos | `Byron/treediff-rs` owns `treediff` on crates.io (general Rust data-structure diff library); `TreeDiff` is also used by an academic AST-diffusion LLM paper and a C++ phylogenetic tree diff tool (`pedroparedesbranco/TreeDiff`). |
| `treediff-engine` | **FREE** (404) | **FREE** (404) | **FREE** | 0 repos | Clean across all major registries while retaining provisional brand recognition. |
| `dendrodiff` | **FREE** (404) | **FREE** (404) | **FREE** | 0 repos | Distinct Greek root (*dendron* = tree), zero conflicts across crates.io, PyPI, npm, and GitHub. |
| `stratumdiff` | **FREE** (404) | **FREE** (404) | **FREE** (404) | 0 repos | Zero conflicts across crates.io, PyPI, npm, and GitHub. |
| `syndelta` | **FREE** (404) | **FREE** (404) | **FREE** (404) | 1 repo | Clean on registries; 1 existing GitHub repo. |
| `morphdiff` | **FREE** (404) | **FREE** (404) | **FREE** (404) | 2 repos | Clean on registries; 2 existing GitHub repos. |

## Recommendation Before Public Release
Because `treediff` is already occupied on `crates.io` by an established Rust crate (`Byron/treediff-rs`) and on `npm`, publishing under the bare crate name `treediff` is not possible on `crates.io` and risks confusion in Rust searches.

**Recommended Publication Identity:**
1. **Primary Brand / Repository Name:** **`DendroDiff`** (`dendrodiff`) — completely collision-free across `crates.io`, `PyPI`, `npm`, and GitHub (`0` existing repositories).
2. **Alternative Namespace-Preserving Crate Prefix:** Keep internal crates published under **`treediff-core` / `treediff-match` / `treediff-engine`** (or `dendrodiff-*`), with CLI alias `treediff` / `dendrodiff`.

Until final publication sign-off, the workspace continues to build the `treediff` CLI binary locally while keeping crate package names collision-free (`treediff-core`, `treediff-lang`, `treediff-match`, `treediff-repo`, `treediff-render`, `treediff-ffi`, `treediff-cli`).
