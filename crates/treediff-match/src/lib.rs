use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::time::Instant;
use treediff_core::{
    AmbiguityRecord, DiffStats, EditOp, FileDiffResult, MatchConfidence, NodeFlags, NodeId,
    NodeMatch, SCHEMA_VERSION, SyntaxTree, TextEdit, verify_reconstruction,
};

#[derive(Clone, Debug)]
pub struct MatchConfig {
    /// Minimum subtree height for Phase 1 top-down exact Merkle matching.
    pub min_topdown_height: u16,
    /// Minimum structural similarity [0.0, 1.0] for fuzzy container/declaration matching.
    pub min_similarity: f32,
    /// Maximum child product L*R before switching from exact LCS/DP to O(N log N) LSH-anchored alignment.
    pub quadratic_cutoff: usize,
    /// Margin below which competing duplicate matches are flagged as ambiguous.
    pub ambiguity_margin: f32,
    /// Enable extract-function / inline-function refactoring detection.
    pub detect_refactorings: bool,
}

impl Default for MatchConfig {
    fn default() -> Self {
        Self {
            min_topdown_height: 2,
            min_similarity: 0.45,
            quadratic_cutoff: 250_000,
            ambiguity_margin: 0.05,
            detect_refactorings: true,
        }
    }
}

pub struct MatchContext<'a> {
    pub left: &'a SyntaxTree,
    pub right: &'a SyntaxTree,
    pub config: MatchConfig,
    pub left_to_right: Vec<NodeId>,
    pub right_to_left: Vec<NodeId>,
    pub left_conf: Vec<Option<MatchConfidence>>,
    pub left_moved: Vec<bool>,
    pub ambiguities: Vec<AmbiguityRecord>,
    pub strategy_used: String,
}

impl<'a> MatchContext<'a> {
    pub fn new(left: &'a SyntaxTree, right: &'a SyntaxTree, config: MatchConfig) -> Self {
        Self {
            left_to_right: vec![NodeId::NONE; left.nodes.len()],
            right_to_left: vec![NodeId::NONE; right.nodes.len()],
            left_conf: vec![None; left.nodes.len()],
            left_moved: vec![false; left.nodes.len()],
            ambiguities: Vec::new(),
            strategy_used: String::from("merkle-hybrid"),
            left,
            right,
            config,
        }
    }

    #[inline]
    pub fn is_left_matched(&self, l: NodeId) -> bool {
        self.left_to_right[l.index()].is_some()
    }

    #[inline]
    pub fn is_right_matched(&self, r: NodeId) -> bool {
        self.right_to_left[r.index()].is_some()
    }

    fn link(&mut self, l: NodeId, r: NodeId, conf: MatchConfidence, moved: bool) {
        if self.is_left_matched(l) || self.is_right_matched(r) {
            return;
        }
        self.left_to_right[l.index()] = r;
        self.right_to_left[r.index()] = l;
        self.left_conf[l.index()] = Some(conf);
        self.left_moved[l.index()] = moved;
    }

    /// Recursively marks two structurally identical subtrees as matched (iterative stack).
    fn link_identical_subtree(
        &mut self,
        l_root: NodeId,
        r_root: NodeId,
        conf: MatchConfidence,
        moved: bool,
    ) {
        let mut stack = vec![(l_root, r_root)];
        while let Some((l, r)) = stack.pop() {
            if self.is_left_matched(l) || self.is_right_matched(r) {
                continue;
            }
            self.link(l, r, conf, moved);
            let ln = self.left.node(l);
            let rn = self.right.node(r);
            if ln.child_count == rn.child_count && ln.child_count > 0 {
                let mut lc = ln.first_child;
                let mut rc = rn.first_child;
                while lc.is_some() && rc.is_some() {
                    stack.push((lc, rc));
                    lc = self.left.node(lc).next_sibling;
                    rc = self.right.node(rc).next_sibling;
                }
            }
        }
    }

    /// Recursively links two alpha-equivalent subtrees (same shape, possibly renamed idents/literals).
    fn link_alpha_subtree(
        &mut self,
        l_root: NodeId,
        r_root: NodeId,
        score: f32,
        moved: bool,
        rename_votes: &mut HashMap<(String, String), u32>,
    ) {
        let mut stack = vec![(l_root, r_root)];
        while let Some((l, r)) = stack.pop() {
            if self.is_left_matched(l) || self.is_right_matched(r) {
                continue;
            }
            let ln = self.left.node(l);
            let rn = self.right.node(r);
            let conf = if ln.exact_hash == rn.exact_hash {
                MatchConfidence::Exact
            } else {
                MatchConfidence::AlphaRenamed { score }
            };
            self.link(l, r, conf, moved);

            if ln.flags.contains(NodeFlags::IS_IDENT) && rn.flags.contains(NodeFlags::IS_IDENT) {
                let lt = self.left.span_text(l);
                let rt = self.right.span_text(r);
                if lt != rt && !lt.is_empty() && !rt.is_empty() {
                    *rename_votes
                        .entry((lt.to_string(), rt.to_string()))
                        .or_insert(0) += 1;
                }
            }

            if ln.child_count == rn.child_count && ln.child_count > 0 {
                let mut lc = ln.first_child;
                let mut rc = rn.first_child;
                while lc.is_some() && rc.is_some() {
                    if self.left.node(lc).alpha_hash == self.right.node(rc).alpha_hash {
                        stack.push((lc, rc));
                    }
                    lc = self.left.node(lc).next_sibling;
                    rc = self.right.node(rc).next_sibling;
                }
            }
        }
    }
}

pub fn diff_trees(
    left: &SyntaxTree,
    right: &SyntaxTree,
    left_path: &str,
    right_path: &str,
    config: MatchConfig,
) -> FileDiffResult {
    let start = Instant::now();

    // Fast path: byte-for-byte identical or identical root Merkle hash + equal text
    if left.root.is_some()
        && right.root.is_some()
        && left.node(left.root).exact_hash == right.node(right.root).exact_hash
        && left.source == right.source
    {
        let elapsed_micros = start.elapsed().as_micros() as u64;
        return FileDiffResult {
            schema_version: SCHEMA_VERSION.to_string(),
            left_path: left_path.to_string(),
            right_path: right_path.to_string(),
            language: right.language.clone(),
            identical: true,
            ops: Vec::new(),
            text_edits: Vec::new(),
            ambiguities: Vec::new(),
            stats: DiffStats {
                left_nodes: left.nodes.len(),
                right_nodes: right.nodes.len(),
                matched_nodes: left.nodes.len(),
                left_parse_errors: left.error_count + left.missing_count,
                right_parse_errors: right.error_count + right.missing_count,
                used_fallback_parser: left.used_fallback_parser || right.used_fallback_parser,
                elapsed_micros,
                reconstruction_verified: true,
                algorithm_strategy: "exact-root-pruned".to_string(),
                ..Default::default()
            },
        };
    }

    let mut ctx = MatchContext::new(left, right, config);
    let mut rename_votes: HashMap<(String, String), u32> = HashMap::new();

    if left.root.is_some() && right.root.is_some() {
        // Root anchor
        ctx.link(
            left.root,
            right.root,
            MatchConfidence::Structural { score: 1.0 },
            false,
        );

        // Phase 0: Fast prefix/suffix & top-level exact child trim
        phase0_top_level_trim(&mut ctx);

        // Phase 1: Lazy Merkle Top-Down height-ordered matching + duplicate disambiguation
        phase1_topdown_merkle(&mut ctx);

        // Phase 2: Alpha-hash move & rename discovery + fuzzy declaration alignment
        phase2_alpha_and_move_discovery(&mut ctx, &mut rename_votes);

        // Phase 3: Adaptive local sequence & container refinement
        phase3_adaptive_refinement(&mut ctx, &mut rename_votes);

        // Phase 4: Mark moved nodes (parent mismatch or order crossing)
        detect_moves(&mut ctx);
    }

    // Phase 5: Synthesize semantic EditOps + verified lossless TextEdits
    let (ops, rename_count, moved_count) = synthesize_edit_ops(&ctx, &rename_votes);
    let text_edits = synthesize_text_edits(&ctx);
    let reconstruction_verified =
        verify_reconstruction(&left.source, &right.source, &text_edits).is_ok();

    let matched_nodes = ctx.left_to_right.iter().filter(|id| id.is_some()).count();
    let inserted_nodes = ctx
        .right_to_left
        .iter()
        .enumerate()
        .filter(|(idx, m)| m.is_none() && right.nodes[*idx].flags.contains(NodeFlags::IS_NAMED))
        .count();
    let deleted_nodes = ctx
        .left_to_right
        .iter()
        .enumerate()
        .filter(|(idx, m)| m.is_none() && left.nodes[*idx].flags.contains(NodeFlags::IS_NAMED))
        .count();
    let updated_nodes = ops
        .iter()
        .filter(|op| matches!(op, EditOp::Update { .. }))
        .count();
    let ambiguous_matches = ctx.ambiguities.len();

    let elapsed_micros = start.elapsed().as_micros() as u64;

    FileDiffResult {
        schema_version: SCHEMA_VERSION.to_string(),
        left_path: left_path.to_string(),
        right_path: right_path.to_string(),
        language: right.language.clone(),
        identical: false,
        ops,
        text_edits,
        ambiguities: ctx.ambiguities,
        stats: DiffStats {
            left_nodes: left.nodes.len(),
            right_nodes: right.nodes.len(),
            matched_nodes,
            inserted_nodes,
            deleted_nodes,
            updated_nodes,
            moved_blocks: moved_count,
            renamed_symbols: rename_count,
            ambiguous_matches,
            left_parse_errors: left.error_count + left.missing_count,
            right_parse_errors: right.error_count + right.missing_count,
            used_fallback_parser: left.used_fallback_parser || right.used_fallback_parser,
            elapsed_micros,
            reconstruction_verified,
            algorithm_strategy: ctx.strategy_used,
        },
    }
}

/// Phase 0: O(top-level) trim of identical leading/trailing children of root.
fn phase0_top_level_trim(ctx: &mut MatchContext<'_>) {
    let lc = ctx.left.children_vec(ctx.left.root);
    let rc = ctx.right.children_vec(ctx.right.root);
    let min_len = lc.len().min(rc.len());

    let mut prefix = 0usize;
    while prefix < min_len {
        let l = lc[prefix];
        let r = rc[prefix];
        let ln = ctx.left.node(l);
        let rn = ctx.right.node(r);
        if ln.exact_hash == rn.exact_hash
            && ln.subtree_size == rn.subtree_size
            && ctx.left.span_text(l) == ctx.right.span_text(r)
        {
            ctx.link_identical_subtree(l, r, MatchConfidence::Exact, false);
            prefix += 1;
        } else {
            break;
        }
    }

    let mut suffix = 0usize;
    while prefix + suffix < min_len {
        let l = lc[lc.len() - 1 - suffix];
        let r = rc[rc.len() - 1 - suffix];
        let ln = ctx.left.node(l);
        let rn = ctx.right.node(r);
        if ln.exact_hash == rn.exact_hash
            && ln.subtree_size == rn.subtree_size
            && ctx.left.span_text(l) == ctx.right.span_text(r)
        {
            ctx.link_identical_subtree(l, r, MatchConfidence::Exact, false);
            suffix += 1;
        } else {
            break;
        }
    }
}

/// Phase 1: Height-ordered Lazy Merkle Top-Down matching with context-aware duplicate disambiguation.
fn phase1_topdown_merkle(ctx: &mut MatchContext<'_>) {
    let min_h = ctx.config.min_topdown_height;
    let mut l_heap: BinaryHeap<(u16, Reverse<u32>, NodeId)> = BinaryHeap::new();
    let mut r_heap: BinaryHeap<(u16, Reverse<u32>, NodeId)> = BinaryHeap::new();

    for c in ctx.left.children(ctx.left.root) {
        if !ctx.is_left_matched(c) && ctx.left.node(c).height >= min_h {
            l_heap.push((ctx.left.node(c).height, Reverse(c.0), c));
        }
    }
    for c in ctx.right.children(ctx.right.root) {
        if !ctx.is_right_matched(c) && ctx.right.node(c).height >= min_h {
            r_heap.push((ctx.right.node(c).height, Reverse(c.0), c));
        }
    }

    let mut l_buckets: HashMap<u64, Vec<NodeId>> = HashMap::new();
    let mut r_buckets: HashMap<u64, Vec<NodeId>> = HashMap::new();

    while let (Some(&(lh, _, _)), Some(&(rh, _, _))) = (l_heap.peek(), r_heap.peek()) {
        if lh > rh {
            let mut pop_l = Vec::new();
            while l_heap.peek().is_some_and(|x| x.0 == lh) {
                pop_l.push(l_heap.pop().unwrap().2);
            }
            for l in pop_l {
                for c in ctx.left.children(l) {
                    if !ctx.is_left_matched(c) && ctx.left.node(c).height >= min_h {
                        l_heap.push((ctx.left.node(c).height, Reverse(c.0), c));
                    }
                }
            }
            continue;
        }
        if rh > lh {
            let mut pop_r = Vec::new();
            while r_heap.peek().is_some_and(|x| x.0 == rh) {
                pop_r.push(r_heap.pop().unwrap().2);
            }
            for r in pop_r {
                for c in ctx.right.children(r) {
                    if !ctx.is_right_matched(c) && ctx.right.node(c).height >= min_h {
                        r_heap.push((ctx.right.node(c).height, Reverse(c.0), c));
                    }
                }
            }
            continue;
        }

        // Equal height h
        let h = lh;
        l_buckets.clear();
        r_buckets.clear();

        let mut l_level = Vec::new();
        while l_heap.peek().is_some_and(|x| x.0 == h) {
            let l = l_heap.pop().unwrap().2;
            if !ctx.is_left_matched(l) {
                l_buckets
                    .entry(ctx.left.node(l).exact_hash)
                    .or_default()
                    .push(l);
                l_level.push(l);
            }
        }
        let mut r_level = Vec::new();
        while r_heap.peek().is_some_and(|x| x.0 == h) {
            let r = r_heap.pop().unwrap().2;
            if !ctx.is_right_matched(r) {
                r_buckets
                    .entry(ctx.right.node(r).exact_hash)
                    .or_default()
                    .push(r);
                r_level.push(r);
            }
        }

        for (hash, l_list) in &l_buckets {
            if let Some(r_list) = r_buckets.get(hash) {
                if l_list.len() == 1 && r_list.len() == 1 {
                    let l = l_list[0];
                    let r = r_list[0];
                    if nodes_compatible(ctx.left, l, ctx.right, r) {
                        ctx.link_identical_subtree(l, r, MatchConfidence::Exact, false);
                    }
                } else {
                    disambiguate_duplicates(ctx, l_list, r_list);
                }
            }
        }

        // Descend into unmatched nodes at level h
        for l in l_level {
            if !ctx.is_left_matched(l) {
                for c in ctx.left.children(l) {
                    if !ctx.is_left_matched(c) && ctx.left.node(c).height >= min_h {
                        l_heap.push((ctx.left.node(c).height, Reverse(c.0), c));
                    }
                }
            }
        }
        for r in r_level {
            if !ctx.is_right_matched(r) {
                for c in ctx.right.children(r) {
                    if !ctx.is_right_matched(c) && ctx.right.node(c).height >= min_h {
                        r_heap.push((ctx.right.node(c).height, Reverse(c.0), c));
                    }
                }
            }
        }
    }
}

fn disambiguate_duplicates(ctx: &mut MatchContext<'_>, l_list: &[NodeId], r_list: &[NodeId]) {
    let mut scored: Vec<(f32, NodeId, NodeId)> = Vec::with_capacity(l_list.len() * r_list.len());
    let l_total = ctx.left.source.len().max(1) as f32;
    let r_total = ctx.right.source.len().max(1) as f32;

    for &l in l_list {
        for &r in r_list {
            if !nodes_compatible(ctx.left, l, ctx.right, r) {
                continue;
            }
            let score = context_score(ctx, l, r, l_total, r_total);
            scored.push((score, l, r));
        }
    }

    // Deterministic descending sort
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.0.cmp(&b.1.0))
            .then_with(|| a.2.0.cmp(&b.2.0))
    });

    for idx in 0..scored.len() {
        let (score, l, r) = scored[idx];
        if ctx.is_left_matched(l) || ctx.is_right_matched(r) {
            continue;
        }
        // Check runner-up score for same `l`
        let mut runner_up = 0.0_f32;
        let mut alt_count = 0_u16;
        for &(s2, l2, r2) in &scored[idx + 1..] {
            if l2 == l && !ctx.is_right_matched(r2) {
                alt_count = alt_count.saturating_add(1);
                if s2 > runner_up {
                    runner_up = s2;
                }
            }
        }
        let conf = if alt_count > 0 && (score - runner_up) < ctx.config.ambiguity_margin {
            ctx.ambiguities.push(AmbiguityRecord {
                node_kind: ctx.left.kind_str(l).to_string(),
                left_span: ctx.left.node(l).span,
                chosen_right_span: ctx.right.node(r).span,
                score,
                candidate_count: alt_count + 1,
                reason: "duplicate exact subtrees with nearly tied context scores".to_string(),
            });
            MatchConfidence::Ambiguous {
                score,
                alternatives: alt_count + 1,
            }
        } else {
            MatchConfidence::Exact
        };
        ctx.link_identical_subtree(l, r, conf, false);
    }
}

fn context_score(ctx: &MatchContext<'_>, l: NodeId, r: NodeId, l_total: f32, r_total: f32) -> f32 {
    let ln = ctx.left.node(l);
    let rn = ctx.right.node(r);

    // 1. Parent match or sketch similarity
    let parent_sim = if ln.parent.is_some() && rn.parent.is_some() {
        if ctx.left_to_right[ln.parent.index()] == rn.parent {
            1.0
        } else {
            0.7 * SyntaxTree::sketch_similarity(
                ctx.left.node(ln.parent).sim_sketch,
                ctx.right.node(rn.parent).sim_sketch,
            )
        }
    } else {
        0.5
    };

    // 2. Sibling neighborhood match/similarity
    let mut sib_hits = 0.0_f32;
    if ln.prev_sibling.is_some() && rn.prev_sibling.is_some() {
        let lp = ctx.left.node(ln.prev_sibling);
        let rp = ctx.right.node(rn.prev_sibling);
        if lp.exact_hash == rp.exact_hash
            || ctx.left_to_right[ln.prev_sibling.index()] == rn.prev_sibling
        {
            sib_hits += 0.5;
        } else if lp.alpha_hash == rp.alpha_hash {
            sib_hits += 0.3;
        }
    }
    if ln.next_sibling.is_some() && rn.next_sibling.is_some() {
        let ls = ctx.left.node(ln.next_sibling);
        let rs = ctx.right.node(rn.next_sibling);
        if ls.exact_hash == rs.exact_hash
            || ctx.left_to_right[ln.next_sibling.index()] == rn.next_sibling
        {
            sib_hits += 0.5;
        } else if ls.alpha_hash == rs.alpha_hash {
            sib_hits += 0.3;
        }
    }

    // 3. Relative position proximity
    let l_pos = ln.span.start as f32 / l_total;
    let r_pos = rn.span.start as f32 / r_total;
    let pos_sim = (1.0 - (l_pos - r_pos).abs()).max(0.0);

    0.45 * parent_sim + 0.30 * sib_hits + 0.25 * pos_sim
}

/// Phase 2: Match unmatched declarations/blocks via `alpha_hash` (renames & moves)
/// and via SimHash + structural overlap for modified/moved declarations.
fn phase2_alpha_and_move_discovery(
    ctx: &mut MatchContext<'_>,
    rename_votes: &mut HashMap<(String, String), u32>,
) {
    let l_cands: Vec<NodeId> = (0..ctx.left.nodes.len())
        .map(|i| NodeId(i as u32))
        .filter(|&id| {
            !ctx.is_left_matched(id)
                && (ctx.left.node(id).flags.contains(NodeFlags::IS_DECL)
                    || ctx.left.node(id).flags.contains(NodeFlags::IS_BLOCK)
                    || ctx.left.node(id).subtree_size >= 6)
        })
        .collect();

    let r_cands: Vec<NodeId> = (0..ctx.right.nodes.len())
        .map(|i| NodeId(i as u32))
        .filter(|&id| {
            !ctx.is_right_matched(id)
                && (ctx.right.node(id).flags.contains(NodeFlags::IS_DECL)
                    || ctx.right.node(id).flags.contains(NodeFlags::IS_BLOCK)
                    || ctx.right.node(id).subtree_size >= 6)
        })
        .collect();

    if l_cands.is_empty() || r_cands.is_empty() {
        return;
    }

    // 2A: Exact alpha_hash matches (handles full identifier/literal renames + moves in O(1))
    let mut r_by_alpha: HashMap<u64, Vec<NodeId>> = HashMap::new();
    for &r in &r_cands {
        r_by_alpha
            .entry(ctx.right.node(r).alpha_hash)
            .or_default()
            .push(r);
    }

    // Process largest subtrees first so outer renamed functions match before inner blocks
    let mut l_sorted = l_cands.clone();
    l_sorted.sort_by_key(|&l| Reverse(ctx.left.node(l).subtree_size));

    let l_total = ctx.left.source.len().max(1) as f32;
    let r_total = ctx.right.source.len().max(1) as f32;

    for &l in &l_sorted {
        if ctx.is_left_matched(l) {
            continue;
        }
        let ah = ctx.left.node(l).alpha_hash;
        if let Some(r_list) = r_by_alpha.get(&ah) {
            let mut best: Option<(f32, NodeId)> = None;
            for &r in r_list {
                if ctx.is_right_matched(r) || !nodes_kind_match(ctx.left, l, ctx.right, r) {
                    continue;
                }
                if ctx.left.node(l).subtree_size != ctx.right.node(r).subtree_size {
                    continue;
                }
                let s = 0.70 + 0.30 * context_score(ctx, l, r, l_total, r_total);
                if best.is_none_or(|(bs, _)| s > bs) {
                    best = Some((s, r));
                }
            }
            if let Some((score, r)) = best {
                ctx.link_alpha_subtree(l, r, score, false, rename_votes);
            }
        }
    }

    // 2B: Fuzzy declaration matching (handles declarations that were BOTH moved/renamed AND edited)
    let l_decls: Vec<NodeId> = l_sorted
        .into_iter()
        .filter(|&id| {
            !ctx.is_left_matched(id) && ctx.left.node(id).flags.contains(NodeFlags::IS_DECL)
        })
        .collect();
    let r_decls: Vec<NodeId> = r_cands
        .into_iter()
        .filter(|&id| {
            !ctx.is_right_matched(id) && ctx.right.node(id).flags.contains(NodeFlags::IS_DECL)
        })
        .collect();

    if l_decls.is_empty() || r_decls.is_empty() {
        return;
    }

    let mut pairs: Vec<(f32, NodeId, NodeId)> = Vec::new();
    for &l in &l_decls {
        let ln = ctx.left.node(l);
        let l_name = ctx.left.declaration_name(l);
        for &r in &r_decls {
            let rn = ctx.right.node(r);
            if !nodes_kind_match(ctx.left, l, ctx.right, r) {
                continue;
            }
            let sketch_sim = SyntaxTree::sketch_similarity(ln.sim_sketch, rn.sim_sketch);
            if sketch_sim < 0.35 {
                continue;
            }
            let size_ratio = (ln.subtree_size.min(rn.subtree_size) as f32)
                / (ln.subtree_size.max(rn.subtree_size).max(1) as f32);
            let name_sim = match (l_name, ctx.right.declaration_name(r)) {
                (Some(a), Some(b)) if a == b => 1.0,
                (Some(a), Some(b)) => bigram_similarity(a, b),
                _ => 0.3,
            };
            let desc_dice = descendant_alpha_dice(ctx.left, l, ctx.right, r);
            let score = 0.30 * sketch_sim + 0.35 * desc_dice + 0.20 * name_sim + 0.15 * size_ratio;
            if score >= ctx.config.min_similarity {
                pairs.push((score, l, r));
            }
        }
    }

    pairs.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.0.cmp(&b.1.0))
    });

    for (score, l, r) in pairs {
        if !ctx.is_left_matched(l) && !ctx.is_right_matched(r) {
            ctx.link(l, r, MatchConfidence::Structural { score }, false);
        }
    }
}

/// Phase 3: Adaptive local sequence & container alignment over matched parent nodes.
fn phase3_adaptive_refinement(
    ctx: &mut MatchContext<'_>,
    rename_votes: &mut HashMap<(String, String), u32>,
) {
    // Process matched containers in breadth-first order from root so newly matched children
    // are also refined recursively!
    let mut queue = std::collections::VecDeque::new();
    let mut in_queue = vec![false; ctx.left.nodes.len()];
    for (i, queued) in in_queue.iter_mut().enumerate().take(ctx.left.nodes.len()) {
        let l = NodeId(i as u32);
        if ctx.is_left_matched(l) && ctx.left.node(l).child_count > 0 {
            queue.push_back(l);
            *queued = true;
        }
    }

    while let Some(l_parent) = queue.pop_front() {
        let r_parent = ctx.left_to_right[l_parent.index()];
        if r_parent.is_none() {
            continue;
        }
        let l_children: Vec<NodeId> = ctx
            .left
            .children(l_parent)
            .filter(|&c| !ctx.is_left_matched(c))
            .collect();
        let r_children: Vec<NodeId> = ctx
            .right
            .children(r_parent)
            .filter(|&c| !ctx.is_right_matched(c))
            .collect();

        if l_children.is_empty() || r_children.is_empty() {
            continue;
        }

        let product = l_children.len().saturating_mul(r_children.len());
        if product > ctx.config.quadratic_cutoff {
            ctx.strategy_used = "adaptive-lsh-anchored".to_string();
            align_children_large(ctx, &l_children, &r_children, rename_votes);
        } else {
            align_children_standard(ctx, &l_children, &r_children, rename_votes);
        }

        // Enqueue any newly matched interior children
        for &lc in &l_children {
            if ctx.is_left_matched(lc) && ctx.left.node(lc).child_count > 0 && !in_queue[lc.index()]
            {
                in_queue[lc.index()] = true;
                queue.push_back(lc);
            }
        }
    }
}

fn align_children_standard(
    ctx: &mut MatchContext<'_>,
    l_children: &[NodeId],
    r_children: &[NodeId],
    rename_votes: &mut HashMap<(String, String), u32>,
) {
    // Step 1: LCS on exact_hash using `similar::capture_diff_slices` (Patience/Myers!)
    let l_hashes: Vec<u64> = l_children
        .iter()
        .map(|&n| ctx.left.node(n).exact_hash)
        .collect();
    let r_hashes: Vec<u64> = r_children
        .iter()
        .map(|&n| ctx.right.node(n).exact_hash)
        .collect();

    let ops = similar::capture_diff_slices(similar::Algorithm::Patience, &l_hashes, &r_hashes);

    for op in ops {
        match op {
            similar::DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                for k in 0..len {
                    let l = l_children[old_index + k];
                    let r = r_children[new_index + k];
                    if nodes_compatible(ctx.left, l, ctx.right, r) {
                        ctx.link_identical_subtree(l, r, MatchConfidence::Exact, false);
                    }
                }
            }
            similar::DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                // Pair up compatible modified children inside replaced spans!
                let ls = &l_children[old_index..old_index + old_len];
                let rs = &r_children[new_index..new_index + new_len];
                pair_gap_children(ctx, ls, rs, rename_votes);
            }
            similar::DiffOp::Delete { .. } | similar::DiffOp::Insert { .. } => {}
        }
    }
}

fn align_children_large(
    ctx: &mut MatchContext<'_>,
    l_children: &[NodeId],
    r_children: &[NodeId],
    rename_votes: &mut HashMap<(String, String), u32>,
) {
    // O(N log N) hash-anchored alignment for huge lists/arrays/monoliths
    let mut r_index: HashMap<u64, Vec<usize>> = HashMap::with_capacity(r_children.len());
    for (j, &r) in r_children.iter().enumerate() {
        r_index
            .entry(ctx.right.node(r).exact_hash)
            .or_default()
            .push(j);
    }

    let mut anchors: Vec<(usize, usize)> = Vec::new();
    let mut used_r = vec![false; r_children.len()];
    for (i, &l) in l_children.iter().enumerate() {
        let eh = ctx.left.node(l).exact_hash;
        if let Some(js) = r_index.get(&eh)
            && js.len() == 1
            && !used_r[js[0]]
        {
            used_r[js[0]] = true;
            anchors.push((i, js[0]));
        }
    }

    // Keep monotonically increasing subsequence of anchors
    let lis = longest_increasing_pairs(&anchors);
    let mut prev_l = 0usize;
    let mut prev_r = 0usize;
    for (ai, aj) in lis {
        if ai > prev_l && aj > prev_r {
            let ls = &l_children[prev_l..ai];
            let rs = &r_children[prev_r..aj];
            if ls.len() * rs.len() <= 4096 {
                pair_gap_children(ctx, ls, rs, rename_votes);
            } else {
                // Bounded window pairing W=16
                let w = ls.len().min(rs.len());
                for k in 0..w {
                    let l = ls[k];
                    let r = rs[k];
                    if nodes_kind_match(ctx.left, l, ctx.right, r) {
                        let sim = SyntaxTree::sketch_similarity(
                            ctx.left.node(l).sim_sketch,
                            ctx.right.node(r).sim_sketch,
                        );
                        if sim >= ctx.config.min_similarity {
                            ctx.link(l, r, MatchConfidence::Heuristic { score: sim }, false);
                        }
                    }
                }
            }
        }
        ctx.link_identical_subtree(
            l_children[ai],
            r_children[aj],
            MatchConfidence::Exact,
            false,
        );
        prev_l = ai + 1;
        prev_r = aj + 1;
    }
    if prev_l < l_children.len() && prev_r < r_children.len() {
        let ls = &l_children[prev_l..];
        let rs = &r_children[prev_r..];
        if ls.len() * rs.len() <= 4096 {
            pair_gap_children(ctx, ls, rs, rename_votes);
        }
    }
}

fn pair_gap_children(
    ctx: &mut MatchContext<'_>,
    ls: &[NodeId],
    rs: &[NodeId],
    rename_votes: &mut HashMap<(String, String), u32>,
) {
    // First pass: exact alpha_hash matches inside the gap
    for &l in ls {
        if ctx.is_left_matched(l) {
            continue;
        }
        let ln = ctx.left.node(l);
        for &r in rs {
            if ctx.is_right_matched(r) {
                continue;
            }
            let rn = ctx.right.node(r);
            if ln.alpha_hash == rn.alpha_hash && nodes_kind_match(ctx.left, l, ctx.right, r) {
                ctx.link_alpha_subtree(l, r, 0.92, false, rename_votes);
                break;
            }
        }
    }

    // Second pass: greedy best structural similarity pairing
    let mut cands: Vec<(f32, NodeId, NodeId)> = Vec::new();
    for (li, &l) in ls.iter().enumerate() {
        if ctx.is_left_matched(l) {
            continue;
        }
        let ln = ctx.left.node(l);
        for (ri, &r) in rs.iter().enumerate() {
            if ctx.is_right_matched(r) {
                continue;
            }
            let rn = ctx.right.node(r);
            if !nodes_kind_match(ctx.left, l, ctx.right, r) {
                continue;
            }
            let sim = if ln.is_leaf() && rn.is_leaf() {
                let lt = ctx.left.span_text(l);
                let rt = ctx.right.span_text(r);
                if lt == rt {
                    1.0
                } else if ln.flags.contains(NodeFlags::IS_IDENT)
                    || ln.flags.contains(NodeFlags::IS_LITERAL)
                {
                    0.55 + 0.40 * bigram_similarity(lt, rt)
                } else {
                    bigram_similarity(lt, rt)
                }
            } else {
                let sk = SyntaxTree::sketch_similarity(ln.sim_sketch, rn.sim_sketch);
                let pos_bonus = if li == ri { 0.08 } else { 0.0 };
                let field_bonus = if ln.field_name == rn.field_name && ln.field_name.0 != 0 {
                    0.25
                } else {
                    0.0
                };
                let singleton_bonus = if ls.len() == 1 && rs.len() == 1 {
                    0.25
                } else {
                    0.0
                };
                sk + pos_bonus + field_bonus + singleton_bonus
            };
            if sim >= ctx.config.min_similarity {
                cands.push((sim.min(1.0), l, r));
            }
        }
    }

    cands.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.0.cmp(&b.1.0))
    });

    for (score, l, r) in cands {
        if !ctx.is_left_matched(l) && !ctx.is_right_matched(r) {
            let ln = ctx.left.node(l);
            let rn = ctx.right.node(r);
            if ln.flags.contains(NodeFlags::IS_IDENT) && rn.flags.contains(NodeFlags::IS_IDENT) {
                let lt = ctx.left.span_text(l);
                let rt = ctx.right.span_text(r);
                if lt != rt {
                    *rename_votes
                        .entry((lt.to_string(), rt.to_string()))
                        .or_insert(0) += 1;
                }
            }
            ctx.link(l, r, MatchConfidence::Structural { score }, false);
        }
    }
}

/// Phase 4: Detects true structural moves in O(N log N) time:
/// 1) Cross-parent moves where `match(parent(l)) != parent(r)`.
/// 2) Within any matched container (file root, class_body, module, etc.), finds the
///    Longest Increasing Subsequence (LIS) of matched declaration children by target span;
///    only declarations outside the stationary LIS backbone are marked moved.
fn detect_moves(ctx: &mut MatchContext<'_>) {
    // Pass A: Cross-parent moves
    for i in 0..ctx.left.nodes.len() {
        let l = NodeId(i as u32);
        let r = ctx.left_to_right[i];
        if r.is_none() {
            continue;
        }
        let ln = ctx.left.node(l);
        let rn = ctx.right.node(r);
        if ln.parent.is_none() || rn.parent.is_none() {
            continue;
        }
        if !ln.flags.contains(NodeFlags::IS_DECL) && ln.subtree_size < 4 {
            continue;
        }
        let expected_r_parent = ctx.left_to_right[ln.parent.index()];
        if expected_r_parent != rn.parent {
            ctx.left_moved[i] = true;
        }
    }

    // Pass B: Minimum-feedback LIS reorder detection per matched container
    for i in 0..ctx.left.nodes.len() {
        let l_parent = NodeId(i as u32);
        let r_parent = ctx.left_to_right[i];
        if r_parent.is_none() || ctx.left.node(l_parent).child_count < 2 {
            continue;
        }
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        let mut child_nodes: Vec<NodeId> = Vec::new();
        let mut sib = ctx.left.node(l_parent).first_child;
        while sib.is_some() {
            let sr = ctx.left_to_right[sib.index()];
            let sn = ctx.left.node(sib);
            if sr.is_some()
                && !ctx.left_moved[sib.index()]
                && sn.flags.contains(NodeFlags::IS_DECL)
                && ctx.right.node(sr).parent == r_parent
            {
                let idx = child_nodes.len();
                child_nodes.push(sib);
                pairs.push((idx, ctx.right.node(sr).span.start as usize));
            }
            sib = sn.next_sibling;
        }
        if child_nodes.len() < 2 {
            continue;
        }
        let lis = longest_increasing_pairs(&pairs);
        if lis.len() == child_nodes.len() {
            continue;
        }
        let mut stationary = vec![false; child_nodes.len()];
        for (idx, _) in lis {
            stationary[idx] = true;
        }
        for (idx, &l_child) in child_nodes.iter().enumerate() {
            if !stationary[idx] {
                ctx.left_moved[l_child.index()] = true;
            }
        }
    }
}

fn synthesize_edit_ops(
    ctx: &MatchContext<'_>,
    rename_votes: &HashMap<(String, String), u32>,
) -> (Vec<EditOp>, usize, usize) {
    let mut ops = Vec::new();
    let mut moved_count = 0usize;

    // 1. Emit Move operations (outermost moved node only so we don't spam every child inside a moved fn)
    for i in 0..ctx.left.nodes.len() {
        if !ctx.left_moved[i] {
            continue;
        }
        let l = NodeId(i as u32);
        let parent = ctx.left.node(l).parent;
        if parent.is_some() && ctx.left_moved[parent.index()] {
            continue;
        }
        let r = ctx.left_to_right[i];
        let conf = ctx.left_conf[i].map(|c| c.score()).unwrap_or(1.0);
        let l_name = ctx.left.declaration_name(l).map(|s| s.to_string());
        let r_name = ctx.right.declaration_name(r).map(|s| s.to_string());
        let renamed_to = match (&l_name, &r_name) {
            (Some(a), Some(b)) if a != b => Some(b.clone()),
            _ => None,
        };
        moved_count += 1;
        ops.push(EditOp::Move {
            node_kind: ctx.left.kind_str(l).to_string(),
            name: l_name,
            left_span: ctx.left.node(l).span,
            right_span: ctx.right.node(r).span,
            left_lines: ctx.left.lines.line_span(ctx.left.node(l).span),
            right_lines: ctx.right.lines.line_span(ctx.right.node(r).span),
            confidence: conf,
            renamed_to,
        });
    }

    // 2. Emit Symbol Rename operations (consistent identifier renames)
    let mut renames: Vec<((String, String), u32)> = rename_votes
        .iter()
        .filter(|(_, count)| **count >= 2)
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    renames.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let rename_count = renames.len();
    for ((old_name, new_name), occurrences) in renames {
        ops.push(EditOp::RenameSymbol {
            old_name,
            new_name,
            occurrences,
            scope: "matched_subtrees".to_string(),
            confidence: (0.75 + 0.05 * (occurrences as f32).min(5.0)).min(0.99),
        });
    }

    // 3. Emit leaf Updates
    for i in 0..ctx.left.nodes.len() {
        let l = NodeId(i as u32);
        let r = ctx.left_to_right[i];
        if r.is_none() {
            continue;
        }
        let ln = ctx.left.node(l);
        let rn = ctx.right.node(r);
        if ln.is_leaf() && rn.is_leaf() {
            let old_text = ctx.left.span_text(l);
            let new_text = ctx.right.span_text(r);
            if old_text != new_text {
                ops.push(EditOp::Update {
                    node_kind: ctx.left.kind_str(l).to_string(),
                    left_span: ln.span,
                    right_span: rn.span,
                    left_lines: ctx.left.lines.line_span(ln.span),
                    right_lines: ctx.right.lines.line_span(rn.span),
                    old_text: preview_text(old_text, 120),
                    new_text: preview_text(new_text, 120),
                    confidence: ctx.left_conf[i].map(|c| c.score()).unwrap_or(0.8),
                });
            }
        }
    }

    // 4. Emit outermost Deletions and Insertions
    let mut deleted_roots = Vec::new();
    for i in 0..ctx.left.nodes.len() {
        let l = NodeId(i as u32);
        if ctx.is_left_matched(l) {
            continue;
        }
        let ln = ctx.left.node(l);
        if !ln.flags.contains(NodeFlags::IS_NAMED) && !ln.flags.contains(NodeFlags::IS_ERROR) {
            continue;
        }
        if ln.parent.is_some() && !ctx.is_left_matched(ln.parent) {
            continue;
        }
        deleted_roots.push(l);
        ops.push(EditOp::Delete {
            node_kind: ctx.left.kind_str(l).to_string(),
            left_span: ln.span,
            left_lines: ctx.left.lines.line_span(ln.span),
            preview: preview_text(ctx.left.span_text(l), 140),
        });
    }

    let mut inserted_roots = Vec::new();
    for i in 0..ctx.right.nodes.len() {
        let r = NodeId(i as u32);
        if ctx.is_right_matched(r) {
            continue;
        }
        let rn = ctx.right.node(r);
        if !rn.flags.contains(NodeFlags::IS_NAMED) && !rn.flags.contains(NodeFlags::IS_ERROR) {
            continue;
        }
        if rn.parent.is_some() && !ctx.is_right_matched(rn.parent) {
            continue;
        }
        inserted_roots.push(r);
        ops.push(EditOp::Insert {
            node_kind: ctx.right.kind_str(r).to_string(),
            right_span: rn.span,
            right_lines: ctx.right.lines.line_span(rn.span),
            preview: preview_text(ctx.right.span_text(r), 140),
        });
    }

    // 5. Optional Extract-Function detection
    if ctx.config.detect_refactorings {
        for &ins in &inserted_roots {
            let rn = ctx.right.node(ins);
            if !rn.flags.contains(NodeFlags::IS_DECL) || rn.subtree_size < 8 {
                continue;
            }
            let Some(new_fn_name) = ctx.right.declaration_name(ins) else {
                continue;
            };
            for &del in &deleted_roots {
                let ln = ctx.left.node(del);
                if ln.subtree_size < 6 {
                    continue;
                }
                let overlap = descendant_alpha_dice(ctx.left, del, ctx.right, ins);
                if overlap >= 0.40 {
                    // Check if the surrounding matched container in right calls `new_fn_name`
                    let parent_l = ln.parent;
                    let parent_r = if parent_l.is_some() {
                        ctx.left_to_right[parent_l.index()]
                    } else {
                        NodeId::NONE
                    };
                    if parent_r.is_some() && ctx.right.span_text(parent_r).contains(new_fn_name) {
                        let from_decl = ctx
                            .left
                            .declaration_name(parent_l)
                            .unwrap_or("<enclosing>")
                            .to_string();
                        ops.push(EditOp::ExtractFunction {
                            from_decl,
                            extracted_name: new_fn_name.to_string(),
                            source_span: ln.span,
                            target_span: rn.span,
                            confidence: (0.60 + 0.35 * overlap).min(0.95),
                        });
                        break;
                    }
                }
            }
        }
    }

    (ops, rename_count, moved_count)
}

/// Synthesizes a lossless, verified byte-level edit script from stationary exact leaf anchors.
fn synthesize_text_edits(ctx: &MatchContext<'_>) -> Vec<TextEdit> {
    // Gather all matched leaf nodes whose text is byte-identical
    let mut anchors: Vec<(u32, u32, u32, u32)> = Vec::new();
    for (i, &r) in ctx.left_to_right.iter().enumerate() {
        if r.is_none() {
            continue;
        }
        let l = NodeId(i as u32);
        let ln = ctx.left.node(l);
        let rn = ctx.right.node(r);
        if ln.is_leaf()
            && rn.is_leaf()
            && !ln.span.is_empty()
            && ctx.left.span_text(l) == ctx.right.span_text(r)
        {
            anchors.push((ln.span.start, ln.span.end, rn.span.start, rn.span.end));
        }
    }
    anchors.sort_by_key(|a| (a.0, a.1, a.2, a.3));

    // Longest non-overlapping monotonic chain in right coordinates
    let mut chain: Vec<(u32, u32, u32, u32)> = Vec::new();
    // Use LIS over right.start on anchors with non-overlapping left spans
    let mut non_overlap_l = Vec::with_capacity(anchors.len());
    let mut last_l_end = 0u32;
    for a in anchors {
        if a.0 >= last_l_end {
            last_l_end = a.1;
            non_overlap_l.push(a);
        }
    }

    let r_pairs: Vec<(usize, usize)> = non_overlap_l
        .iter()
        .enumerate()
        .map(|(idx, a)| (idx, a.2 as usize))
        .collect();
    let lis = longest_increasing_pairs(&r_pairs);
    let mut prev_r_end = 0u32;
    for (idx, _) in lis {
        let a = non_overlap_l[idx];
        if a.2 >= prev_r_end {
            prev_r_end = a.3;
            chain.push(a);
        }
    }

    let mut edits = Vec::new();
    let mut l_cur = 0u32;
    let mut r_cur = 0u32;
    for (ls, le, rs, re) in chain {
        if ctx.left.source[l_cur as usize..ls as usize]
            != ctx.right.source[r_cur as usize..rs as usize]
        {
            edits.push(TextEdit {
                start: l_cur,
                end: ls,
                replacement: ctx.right.source[r_cur as usize..rs as usize].to_string(),
            });
        }
        l_cur = le;
        r_cur = re;
    }

    let l_end = ctx.left.source.len() as u32;
    let r_end = ctx.right.source.len() as u32;
    if ctx.left.source[l_cur as usize..l_end as usize]
        != ctx.right.source[r_cur as usize..r_end as usize]
    {
        edits.push(TextEdit {
            start: l_cur,
            end: l_end,
            replacement: ctx.right.source[r_cur as usize..r_end as usize].to_string(),
        });
    }

    edits
}

/// Returns all matched `(left, right)` node pairs for rendering and analysis.
pub fn extract_matches(ctx: &MatchContext<'_>) -> Vec<NodeMatch> {
    let mut out = Vec::new();
    for (i, &r) in ctx.left_to_right.iter().enumerate() {
        if r.is_some() {
            out.push(NodeMatch {
                left: NodeId(i as u32),
                right: r,
                confidence: ctx.left_conf[i].unwrap_or(MatchConfidence::Exact),
                is_moved: ctx.left_moved[i],
            });
        }
    }
    out
}

fn nodes_compatible(left: &SyntaxTree, l: NodeId, right: &SyntaxTree, r: NodeId) -> bool {
    let ln = left.node(l);
    let rn = right.node(r);
    ln.subtree_size == rn.subtree_size
        && ln.height == rn.height
        && left.kind_str(l) == right.kind_str(r)
        && (!ln.is_leaf() || left.span_text(l) == right.span_text(r))
}

fn nodes_kind_match(left: &SyntaxTree, l: NodeId, right: &SyntaxTree, r: NodeId) -> bool {
    left.kind_str(l) == right.kind_str(r)
        || (left.node(l).flags.contains(NodeFlags::IS_ERROR)
            && right.node(r).flags.contains(NodeFlags::IS_ERROR))
}

fn descendant_alpha_dice(left: &SyntaxTree, l: NodeId, right: &SyntaxTree, r: NodeId) -> f32 {
    let mut la = collect_descendant_alphas(left, l, 256);
    let mut ra = collect_descendant_alphas(right, r, 256);
    if la.is_empty() || ra.is_empty() {
        return 0.0;
    }
    la.sort_unstable();
    ra.sort_unstable();
    let mut i = 0;
    let mut j = 0;
    let mut matches = 0usize;
    while i < la.len() && j < ra.len() {
        match la[i].cmp(&ra[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                matches += 1;
                i += 1;
                j += 1;
            }
        }
    }
    (2.0 * matches as f32) / (la.len() + ra.len()) as f32
}

fn collect_descendant_alphas(tree: &SyntaxTree, root: NodeId, limit: usize) -> Vec<u64> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(nid) = stack.pop() {
        if out.len() >= limit {
            break;
        }
        let n = tree.node(nid);
        if n.height <= 2 || n.is_leaf() {
            out.push(n.alpha_hash);
        }
        let mut c = n.last_child;
        while c.is_some() {
            stack.push(c);
            c = tree.node(c).prev_sibling;
        }
    }
    out
}

fn bigram_similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.0;
    }
    if a.len() < 2 || b.len() < 2 {
        return 0.0;
    }
    let ab: Vec<[u8; 2]> = a.as_bytes().windows(2).map(|w| [w[0], w[1]]).collect();
    let bb: Vec<[u8; 2]> = b.as_bytes().windows(2).map(|w| [w[0], w[1]]).collect();
    let mut used = vec![false; bb.len()];
    let mut hit = 0usize;
    for bg in &ab {
        for (j, b2) in bb.iter().enumerate() {
            if !used[j] && bg == b2 {
                used[j] = true;
                hit += 1;
                break;
            }
        }
    }
    (2.0 * hit as f32) / (ab.len() + bb.len()) as f32
}

fn longest_increasing_pairs(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let n = pairs.len();
    let mut tails: Vec<usize> = Vec::new();
    let mut prev = vec![usize::MAX; n];
    for (idx, &(_, y)) in pairs.iter().enumerate() {
        let pos = tails.partition_point(|&ti| pairs[ti].1 < y);
        if pos > 0 {
            prev[idx] = tails[pos - 1];
        }
        if pos == tails.len() {
            tails.push(idx);
        } else {
            tails[pos] = idx;
        }
    }
    let mut res = Vec::with_capacity(tails.len());
    let mut cur = *tails.last().unwrap();
    while cur != usize::MAX {
        res.push(pairs[cur]);
        cur = prev[cur];
    }
    res.reverse();
    res
}

fn preview_text(s: &str, max_chars: usize) -> String {
    let single_line: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.chars().count() <= max_chars {
        single_line
    } else {
        let mut out: String = single_line
            .chars()
            .take(max_chars.saturating_sub(3))
            .collect();
        out.push_str("...");
        out
    }
}
