# Roadmap

## v0.1.0 (Current Release)
- Arena-allocated CST/AST with dual Merkle (`exact_hash`, `alpha_hash`) and `sim_sketch` descriptors
- 17 native Tree-sitter languages + structural delimiter/indentation fallback parser
- 5-phase hybrid matcher: lazy top-down, duplicate context disambiguation, move/rename/extract-function detection, adaptive O(N log N) monolith alignment, and verified lossless reconstruction
- Parallel directory and Git revision diffing with cross-file move detection
- Terminal (`inline`, `side-by-side`, `unified`, `summary`), versioned JSON (`1.0`), and patch outputs
- `GIT_EXTERNAL_DIFF` protocol support, C-ABI FFI (`treediff_ffi`), and Python bindings (`treediff_py`)

## v0.2.0
- 3-way structural merge driver (`treediff merge`)
- Additional languages (C#, PHP, Kotlin, Swift, SQL, Lua)
- Incremental Tree-sitter re-parsing across long Git commit histories (HyperAST-style commit DAG cache)
- WebAssembly (`wasm32-unknown-unknown`) package for browser and edge IDEs
- LSP / Neovim / VS Code native integrations
