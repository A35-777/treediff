# Treediff Architecture

Treediff is designed as a modular, zero-pointer-per-node structural code intelligence and AST diff engine written in Rust.

## Workspace Crates

1. **`treediff-core`**
   - **Arena CST/AST (`SyntaxTree`, `AstNode`, `NodeId`)**: Contiguous `Vec<AstNode>` with 32-bit indices (`u32`) instead of heap-allocated pointers.
   - **String Interner (`StringInterner`, `SymbolId`)**: Single contiguous UTF-8 buffer with open-addressing hash lookup.
   - **Dual Merkle Fingerprinting (`exact_hash`, `alpha_hash`) & Structural Sketch (`sim_sketch`)**:
     - `exact_hash`: Exact structural Merkle hash of `(kind, field_name, label, children)`.
     - `alpha_hash`: Structure-only Merkle hash where user-chosen identifiers and literals are abstracted to canonical slot tags while preserving syntax structure and operators.
     - `sim_sketch`: 64-bit packed 16x4-bit saturating feature histogram enabling $O(1)$ approximate subtree similarity estimation.
   - **Lossless Reconstruction (`TextEdit`, `apply_text_edits`, `verify_reconstruction`)**: Every diff produces a non-overlapping byte patch verified against the target source byte-for-byte.

2. **`treediff-lang`**
   - Compiles 17 Tree-sitter language grammars natively into the binary (`rust`, `python`, `javascript`, `typescript`, `tsx`, `go`, `c`, `cpp`, `java`, `json`, `toml`, `yaml`, `html`, `css`, `bash`, `ruby`, `zig`).
   - **Error-Tolerant Partial AST Recovery**: `ERROR` nodes are lexically tokenized into `error_ident`, `error_number`, `error_string`, `error_punct` subtrees so broken files retain fine-grained structural matching.
   - **Structural Fallback Parser**: Balanced-delimiter (`{}`, `()`, `[]`) + line/statement parser for unsupported languages or files hitting parser limits.
   - **Safety Limits (`ParseConfig`)**: Iterative `TreeCursor` traversal (no recursion stack overflow) with configurable `max_bytes`, `max_depth`, and `timeout_micros`.

3. **`treediff-match`**
   - Adaptive 5-phase hybrid matching pipeline (`diff_trees`):
     - Phase 0: $O(1)$ identical-root shortcut + top-level prefix/suffix pruning.
     - Phase 1: Height-ordered lazy Merkle top-down matching + context-aware duplicate disambiguation (`AmbiguityRecord`).
     - Phase 2: `alpha_hash` move/rename discovery + SimHash/dice fuzzy declaration alignment.
     - Phase 3: Adaptive sequence refinement (Patience/Myers for $L \times R \le 250{,}000$; $O(N \log N)$ hash-anchored LIS + bounded window for monoliths).
     - Phase 4: Move detection across parent scopes and declaration order inversions.
     - Phase 5: Semantic edit script synthesis (`Move`, `RenameSymbol`, `ExtractFunction`, `Update`, `Insert`, `Delete`) + verified `TextEdit` generation.

4. **`treediff-repo`**
   - Parallel directory and Git revision diffing (`rayon` + `ignore` + `git cat-file`).
   - **Cross-File Move Detection**: Identifies functions, classes, and structs relocated or renamed across files in a commit or directory tree.

5. **`treediff-render`**
   - Human-readable terminal views (`inline`, `side-by-side`, `unified`, `summary`) and machine-readable outputs (`json` schema `1.0`, `patch`).

6. **`treediff-ffi`**
   - C-ABI shared library (`treediff_diff_json`, `treediff_free_string`) consumed by `bindings/python/treediff_py` and external tools.

7. **`treediff-cli`**
   - CLI binary `treediff` supporting file pairs, directories, `--git` revisions, 7-arg `GIT_EXTERNAL_DIFF`, `--batch` JSONL, `.treediff.json` config, `--verify`, and `--exit-code`.
