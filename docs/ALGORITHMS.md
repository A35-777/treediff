# Matching Algorithms & Invariants

## Why Existing Structural Differs Struggle

- **Difftastic (Dijkstra over flattened S-expressions)**: Finds optimal ordered alignments within localized chunks, but does not detect moved declarations, symbol renames, or cross-file relocations, and falls back to line diff when the $O(L \times R)$ search graph exceeds its node/byte limit.
- **GumTree (Java Top-Down + Bottom-Up)**: Captures moves well, but incurs JVM startup and per-node object overhead, and uses arbitrary tie-breaking on duplicated subtrees (e.g. repeated `return None;` or `Err(e)`).
- **Diffsitter (Leaf LCS)**: Loses container hierarchy and does not track moves or renames.

## Treediff's Hybrid Pipeline

### 1. Dual Merkle + SimHash Representation
Every CST node stores three 64-bit descriptors computed in a single iterative post-order pass:
- `exact_hash`: Exact structural subtree fingerprint.
- `alpha_hash`: Structure modulo identifier names and literal values.
- `sim_sketch`: 16x4-bit saturating multiset sketch over node kinds (`sketch_similarity` runs in ~16 bitwise operations).

### 2. Duplicate Disambiguation
When $k > 1$ identical subtrees exist at height $h$, Treediff ranks candidate pairs $(l, r)$ using:
$$\text{ctx}(l, r) = 0.45 \cdot \text{parent\_sim}(l, r) + 0.30 \cdot \text{sibling\_dice}(l, r) + 0.25 \cdot (1 - |\text{pos}_L(l) - \text{pos}_R(r)|)$$
If the winning candidate's margin over the runner-up is smaller than `ambiguity_margin` (`0.05` by default), Treediff emits `MatchConfidence::Ambiguous` and records an `AmbiguityRecord` instead of silently fabricating certainty.

### 3. Adaptive Complexity Guard
Inside matched containers with child counts $(L, R)$:
- If $L \times R \le 250{,}000$, Patience diff (`similar`) aligns children on `exact_hash`, followed by `alpha_hash` and `sim_sketch` gap pairing.
- If $L \times R > 250{,}000$, Treediff automatically switches to `adaptive-lsh-anchored` mode: unique-hash anchors + $O(N \log N)$ Longest Increasing Subsequence + bounded gap alignment, preventing quadratic blowups on generated code and large monoliths.

### 4. Lossless Reconstruction Invariant
For any input pair `(left, right)`, `synthesize_text_edits` extracts a monotonic chain of non-overlapping byte-identical leaf anchors and emits exact byte replacements for the gaps between them. `verify_reconstruction(left, right, text_edits)` guarantees:
$$\text{apply\_text\_edits}(\text{left}, \text{text\_edits}) \equiv \text{right}$$
byte-for-byte.
