use crate::interner::{StringInterner, SymbolId};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Compact 32-bit node index into [`SyntaxTree`].
/// `NodeId::NONE` (`u32::MAX`) denotes null/absent.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct NodeId(pub u32);

impl NodeId {
    pub const NONE: Self = Self(u32::MAX);

    #[inline]
    pub const fn is_none(self) -> bool {
        self.0 == u32::MAX
    }

    #[inline]
    pub const fn is_some(self) -> bool {
        self.0 != u32::MAX
    }

    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Debug for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_none() {
            write!(f, "Node(NONE)")
        } else {
            write!(f, "Node({})", self.0)
        }
    }
}

/// Byte span `[start, end)` in the UTF-8 source buffer.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    #[inline]
    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    #[inline]
    pub const fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }

    #[inline]
    pub fn slice(self, src: &str) -> &str {
        let s = (self.start as usize).min(src.len());
        let e = (self.end as usize).min(src.len()).max(s);
        &src[s..e]
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}

/// 1-based line and column range for human diagnostics and JSON outputs.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct LineSpan {
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

/// Semantic and syntactic classification bitflags for an [`AstNode`].
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
#[repr(transparent)]
pub struct NodeFlags(pub u16);

impl NodeFlags {
    pub const NONE: Self = Self(0);
    pub const IS_NAMED: Self = Self(1 << 0);
    pub const IS_LEAF: Self = Self(1 << 1);
    pub const IS_ERROR: Self = Self(1 << 2);
    pub const IS_MISSING: Self = Self(1 << 3);
    pub const IS_IDENT: Self = Self(1 << 4);
    pub const IS_LITERAL: Self = Self(1 << 5);
    pub const IS_DECL: Self = Self(1 << 6);
    pub const IS_BLOCK: Self = Self(1 << 7);
    pub const IS_COMMENT: Self = Self(1 << 8);
    pub const IS_CONTROL_FLOW: Self = Self(1 << 9);
    pub const IS_CALL: Self = Self(1 << 10);
    pub const IS_UNORDERED_CONTAINER: Self = Self(1 << 11);

    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// Compact arena-allocated syntax node (zero per-node heap allocations).
#[derive(Clone, Copy, Debug)]
pub struct AstNode {
    pub kind: SymbolId,
    pub field_name: SymbolId,
    pub label: SymbolId,
    pub span: Span,
    pub parent: NodeId,
    pub first_child: NodeId,
    pub last_child: NodeId,
    pub next_sibling: NodeId,
    pub prev_sibling: NodeId,
    pub child_count: u32,
    pub subtree_size: u32,
    pub height: u16,
    pub flags: NodeFlags,
    /// Exact structural Merkle hash (includes node kind, field, label, and children).
    pub exact_hash: u64,
    /// Alpha-equivalent Merkle hash (identifiers & literals abstracted to syntactic slots).
    pub alpha_hash: u64,
    /// 64-bit structural SimHash sketch for O(1) approximate subtree similarity via Hamming distance.
    pub sim_sketch: u64,
}

impl AstNode {
    #[inline]
    pub fn is_leaf(&self) -> bool {
        self.first_child.is_none()
    }
}

/// Fast splitmix64 mixer for deterministic Merkle hash combination.
#[inline]
pub const fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
pub const fn combine_hash(acc: u64, val: u64) -> u64 {
    mix64(acc ^ val.wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

/// Precomputed line-start offsets for O(log L) byte-offset -> line/col mapping.
#[derive(Clone, Debug)]
pub struct LineIndex {
    starts: Vec<u32>,
}

impl LineIndex {
    pub fn new(src: &str) -> Self {
        let mut starts = Vec::with_capacity((src.len() / 32).max(16));
        starts.push(0);
        for (i, b) in src.bytes().enumerate() {
            if b == b'\n' {
                starts.push((i + 1) as u32);
            }
        }
        Self { starts }
    }

    #[inline]
    pub fn line_col(&self, offset: u32) -> (u32, u32) {
        let idx = match self.starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line = (idx + 1) as u32;
        let col = offset.saturating_sub(self.starts[idx]) + 1;
        (line, col)
    }

    #[inline]
    pub fn line_span(&self, span: Span) -> LineSpan {
        let (sl, sc) = self.line_col(span.start);
        let (el, ec) = self.line_col(span.end);
        LineSpan {
            start_line: sl,
            start_col: sc,
            end_line: el,
            end_col: ec,
        }
    }

    #[inline]
    pub fn line_count(&self) -> usize {
        self.starts.len()
    }
}

/// Contiguous arena CST/AST with dual Merkle fingerprints and SimHash sketches.
#[derive(Clone)]
pub struct SyntaxTree {
    pub language: String,
    pub source: String,
    pub interner: StringInterner,
    pub nodes: Vec<AstNode>,
    pub root: NodeId,
    pub lines: LineIndex,
    pub error_count: u32,
    pub missing_count: u32,
    pub used_fallback_parser: bool,
}

impl SyntaxTree {
    pub fn new(language: impl Into<String>, source: String) -> Self {
        let cap_nodes = (source.len() / 6).max(32);
        let lines = LineIndex::new(&source);
        Self {
            language: language.into(),
            source,
            interner: StringInterner::with_capacity(cap_nodes / 2, 4096),
            nodes: Vec::with_capacity(cap_nodes),
            root: NodeId::NONE,
            lines,
            error_count: 0,
            missing_count: 0,
            used_fallback_parser: false,
        }
    }

    pub fn alloc_node(
        &mut self,
        kind: &str,
        field_name: &str,
        label: &str,
        span: Span,
        flags: NodeFlags,
    ) -> NodeId {
        let kind_id = self.interner.intern(kind);
        let field_id = if field_name.is_empty() {
            SymbolId::EMPTY
        } else {
            self.interner.intern(field_name)
        };
        let label_id = if label.is_empty() {
            SymbolId::EMPTY
        } else {
            self.interner.intern(label)
        };
        let id = NodeId(self.nodes.len() as u32);
        if flags.contains(NodeFlags::IS_ERROR) {
            self.error_count += 1;
        }
        if flags.contains(NodeFlags::IS_MISSING) {
            self.missing_count += 1;
        }
        self.nodes.push(AstNode {
            kind: kind_id,
            field_name: field_id,
            label: label_id,
            span,
            parent: NodeId::NONE,
            first_child: NodeId::NONE,
            last_child: NodeId::NONE,
            next_sibling: NodeId::NONE,
            prev_sibling: NodeId::NONE,
            child_count: 0,
            subtree_size: 1,
            height: 1,
            flags,
            exact_hash: 0,
            alpha_hash: 0,
            sim_sketch: 0,
        });
        id
    }

    /// Allocates a node whose label is optionally sliced directly from `self.source[span]`
    /// without requiring an external borrow of `self.source`.
    pub fn alloc_span_node(
        &mut self,
        kind: &str,
        field_name: &str,
        span: Span,
        use_span_as_label: bool,
        flags: NodeFlags,
    ) -> NodeId {
        let kind_id = self.interner.intern(kind);
        let field_id = if field_name.is_empty() {
            SymbolId::EMPTY
        } else {
            self.interner.intern(field_name)
        };
        let label_id = if use_span_as_label {
            let s = (span.start as usize).min(self.source.len());
            let e = (span.end as usize).min(self.source.len()).max(s);
            let txt = &self.source[s..e];
            if txt.is_empty() {
                SymbolId::EMPTY
            } else {
                self.interner.intern(txt)
            }
        } else {
            SymbolId::EMPTY
        };
        let id = NodeId(self.nodes.len() as u32);
        if flags.contains(NodeFlags::IS_ERROR) {
            self.error_count += 1;
        }
        if flags.contains(NodeFlags::IS_MISSING) {
            self.missing_count += 1;
        }
        self.nodes.push(AstNode {
            kind: kind_id,
            field_name: field_id,
            label: label_id,
            span,
            parent: NodeId::NONE,
            first_child: NodeId::NONE,
            last_child: NodeId::NONE,
            next_sibling: NodeId::NONE,
            prev_sibling: NodeId::NONE,
            child_count: 0,
            subtree_size: 1,
            height: 1,
            flags,
            exact_hash: 0,
            alpha_hash: 0,
            sim_sketch: 0,
        });
        id
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        self.nodes[child.index()].parent = parent;
        let last = self.nodes[parent.index()].last_child;
        if last.is_none() {
            self.nodes[parent.index()].first_child = child;
            self.nodes[parent.index()].last_child = child;
        } else {
            self.nodes[last.index()].next_sibling = child;
            self.nodes[child.index()].prev_sibling = last;
            self.nodes[parent.index()].last_child = child;
        }
        self.nodes[parent.index()].child_count += 1;
    }

    #[inline]
    pub fn node(&self, id: NodeId) -> &AstNode {
        &self.nodes[id.index()]
    }

    #[inline]
    pub fn kind_str(&self, id: NodeId) -> &str {
        self.interner.resolve(self.nodes[id.index()].kind)
    }

    #[inline]
    pub fn field_str(&self, id: NodeId) -> &str {
        self.interner.resolve(self.nodes[id.index()].field_name)
    }

    #[inline]
    pub fn label_str(&self, id: NodeId) -> &str {
        self.interner.resolve(self.nodes[id.index()].label)
    }

    #[inline]
    pub fn span_text(&self, id: NodeId) -> &str {
        self.nodes[id.index()].span.slice(&self.source)
    }

    pub fn children(&self, id: NodeId) -> ChildIter<'_> {
        ChildIter {
            tree: self,
            cur: self.nodes[id.index()].first_child,
        }
    }

    pub fn children_vec(&self, id: NodeId) -> Vec<NodeId> {
        let count = self.nodes[id.index()].child_count as usize;
        let mut out = Vec::with_capacity(count);
        let mut cur = self.nodes[id.index()].first_child;
        while cur.is_some() {
            out.push(cur);
            cur = self.nodes[cur.index()].next_sibling;
        }
        out
    }

    /// Computes bottom-up `subtree_size`, `height`, `exact_hash`, `alpha_hash`,
    /// and 64-bit `sim_sketch` iteratively (safe for arbitrarily deep ASTs, no stack overflow).
    pub fn finalize_hashes(&mut self) {
        if self.root.is_none() || self.nodes.is_empty() {
            return;
        }

        // Iterative post-order traversal using explicit stack
        let n = self.nodes.len();
        let mut post_order = Vec::with_capacity(n);
        let mut stack = Vec::with_capacity(64);
        stack.push((self.root, false));
        while let Some((nid, visited)) = stack.pop() {
            if visited {
                post_order.push(nid);
            } else {
                stack.push((nid, true));
                // Push children in reverse so first_child is processed first
                let mut cur = self.nodes[nid.index()].last_child;
                while cur.is_some() {
                    stack.push((cur, false));
                    cur = self.nodes[cur.index()].prev_sibling;
                }
            }
        }

        const IDENT_ALPHA_TAG: u64 = 0x1D3A_771F_9000_0001;
        const LIT_ALPHA_TAG: u64 = 0x1D3A_771F_9000_0002;

        // Track a 64-element signed bit-counter sketch per node only for interior aggregation?
        // Actually a lightweight deterministic 64-bit MinHash/SimHash using XOR/rotate + weighted kind buckets
        // or 8-byte nibbles (16 4-bit saturating counters packed into u64!) gives exact cosine-like bag similarity in 1 u64!
        // Let's use 16 x 4-bit saturating feature counters packed into u64 (`sim_sketch`)!
        // Two subtrees with similar node-kind multisets share high nibble overlap!
        for &nid in &post_order {
            let node = self.nodes[nid.index()];
            let kind_h = self.interner.hash_of(node.kind);
            let field_h = self.interner.hash_of(node.field_name);
            let label_h = self.interner.hash_of(node.label);

            let mut exact = combine_hash(kind_h, field_h);
            let mut alpha = combine_hash(kind_h, field_h);

            // Base nibble bucket from node kind (skip pure punctuation if unnamed)
            let mut sketch: u64 = 0;
            if node.flags.contains(NodeFlags::IS_NAMED) || node.first_child.is_none() {
                let bucket = ((kind_h >> 4) & 0xF) as u32;
                sketch = add_nibble(sketch, bucket, 1);
            }

            if node.first_child.is_none() {
                // Leaf node
                exact = combine_hash(exact, label_h);
                if node.flags.contains(NodeFlags::IS_IDENT) {
                    alpha = combine_hash(alpha, IDENT_ALPHA_TAG);
                } else if node.flags.contains(NodeFlags::IS_LITERAL) {
                    alpha = combine_hash(alpha, LIT_ALPHA_TAG);
                } else {
                    alpha = combine_hash(alpha, label_h);
                }
                let nref = &mut self.nodes[nid.index()];
                nref.subtree_size = 1;
                nref.height = 1;
                nref.exact_hash = exact;
                nref.alpha_hash = alpha;
                nref.sim_sketch = sketch;
            } else {
                let mut size: u32 = 1;
                let mut max_h: u16 = 0;
                let unordered = node.flags.contains(NodeFlags::IS_UNORDERED_CONTAINER);

                if unordered {
                    // Commutative hash combination for unordered containers (e.g. JSON objects, import blocks)
                    let mut child_exact_acc: u64 = 0;
                    let mut child_alpha_acc: u64 = 0;
                    let mut cur = node.first_child;
                    while cur.is_some() {
                        let c = self.nodes[cur.index()];
                        size = size.saturating_add(c.subtree_size);
                        if c.height > max_h {
                            max_h = c.height;
                        }
                        child_exact_acc = child_exact_acc.wrapping_add(mix64(c.exact_hash));
                        child_alpha_acc = child_alpha_acc.wrapping_add(mix64(c.alpha_hash));
                        sketch = saturating_add_nibbles(sketch, c.sim_sketch);
                        cur = c.next_sibling;
                    }
                    exact = combine_hash(exact, child_exact_acc);
                    alpha = combine_hash(alpha, child_alpha_acc);
                } else {
                    let mut cur = node.first_child;
                    while cur.is_some() {
                        let c = self.nodes[cur.index()];
                        size = size.saturating_add(c.subtree_size);
                        if c.height > max_h {
                            max_h = c.height;
                        }
                        exact = combine_hash(exact, c.exact_hash);
                        alpha = combine_hash(alpha, c.alpha_hash);
                        sketch = saturating_add_nibbles(sketch, c.sim_sketch);
                        cur = c.next_sibling;
                    }
                }

                // Also fold label if non-empty
                if node.label != SymbolId::EMPTY {
                    exact = combine_hash(exact, label_h);
                }

                let nref = &mut self.nodes[nid.index()];
                nref.subtree_size = size;
                nref.height = max_h.saturating_add(1);
                nref.exact_hash = exact;
                nref.alpha_hash = alpha;
                nref.sim_sketch = sketch;
            }
        }
    }

    /// Computes normalized similarity in `[0.0, 1.0]` between two nodes' 16x4-bit structural sketches.
    #[inline]
    pub fn sketch_similarity(a: u64, b: u64) -> f32 {
        let mut inter: u32 = 0;
        let mut union: u32 = 0;
        for i in 0..16 {
            let shift = i * 4;
            let va = ((a >> shift) & 0xF) as u32;
            let vb = ((b >> shift) & 0xF) as u32;
            inter += va.min(vb);
            union += va.max(vb);
        }
        if union == 0 {
            1.0
        } else {
            inter as f32 / union as f32
        }
    }

    /// Best-effort semantic name of a declaration node (e.g., function/class/struct/var name).
    pub fn declaration_name(&self, id: NodeId) -> Option<&str> {
        let mut cur = self.nodes[id.index()].first_child;
        while cur.is_some() {
            let field = self.field_str(cur);
            if field == "name" || field == "declarator" {
                let text = self.span_text(cur).trim();
                if !text.is_empty() && text.len() <= 128 {
                    return Some(text);
                }
            }
            cur = self.nodes[cur.index()].next_sibling;
        }
        // Fallback: first identifier child
        let mut cur = self.nodes[id.index()].first_child;
        while cur.is_some() {
            if self.nodes[cur.index()].flags.contains(NodeFlags::IS_IDENT) {
                return Some(self.span_text(cur));
            }
            cur = self.nodes[cur.index()].next_sibling;
        }
        None
    }
}

#[inline]
fn add_nibble(sketch: u64, bucket: u32, delta: u32) -> u64 {
    let shift = bucket * 4;
    let cur = ((sketch >> shift) & 0xF) as u32;
    let next = (cur + delta).min(15) as u64;
    (sketch & !(0xF_u64 << shift)) | (next << shift)
}

#[inline]
fn saturating_add_nibbles(a: u64, b: u64) -> u64 {
    let mut out = 0u64;
    for i in 0..16 {
        let shift = i * 4;
        let va = (a >> shift) & 0xF;
        let vb = (b >> shift) & 0xF;
        let sum = (va + vb).min(15);
        out |= sum << shift;
    }
    out
}

pub struct ChildIter<'a> {
    tree: &'a SyntaxTree,
    cur: NodeId,
}

impl<'a> Iterator for ChildIter<'a> {
    type Item = NodeId;

    fn next(&mut self) -> Option<Self::Item> {
        if self.cur.is_none() {
            return None;
        }
        let id = self.cur;
        self.cur = self.tree.nodes[id.index()].next_sibling;
        Some(id)
    }
}
