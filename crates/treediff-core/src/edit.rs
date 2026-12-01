use crate::tree::{LineSpan, NodeId, Span};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SCHEMA_VERSION: &str = "1.0";

#[derive(Debug, Error)]
pub enum ReconstructionError {
    #[error("overlapping edit at byte {offset}, previous edit ended at {prev_end}")]
    OverlappingEdit { offset: u32, prev_end: u32 },
    #[error("edit span {start}..{end} out of bounds for source length {len}")]
    OutOfBounds { start: u32, end: u32, len: usize },
    #[error("edit offset {offset} does not lie on a UTF-8 char boundary")]
    InvalidCharBoundary { offset: u32 },
    #[error("reconstructed output differs from target (len {actual} vs expected {expected})")]
    Mismatch { actual: usize, expected: usize },
}

/// Confidence & ambiguity metadata for a structural match.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MatchConfidence {
    Exact,
    Structural { score: f32 },
    AlphaRenamed { score: f32 },
    Heuristic { score: f32 },
    Ambiguous { score: f32, alternatives: u16 },
}

impl MatchConfidence {
    pub fn score(self) -> f32 {
        match self {
            Self::Exact => 1.0,
            Self::Structural { score }
            | Self::AlphaRenamed { score }
            | Self::Heuristic { score }
            | Self::Ambiguous { score, .. } => score,
        }
    }

    pub fn is_ambiguous(self) -> bool {
        matches!(self, Self::Ambiguous { .. })
    }
}

/// A paired node alignment between left and right trees.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct NodeMatch {
    pub left: NodeId,
    pub right: NodeId,
    pub confidence: MatchConfidence,
    pub is_moved: bool,
}

/// High-level semantic and structural edit operation.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditOp {
    Insert {
        node_kind: String,
        right_span: Span,
        right_lines: LineSpan,
        preview: String,
    },
    Delete {
        node_kind: String,
        left_span: Span,
        left_lines: LineSpan,
        preview: String,
    },
    Update {
        node_kind: String,
        left_span: Span,
        right_span: Span,
        left_lines: LineSpan,
        right_lines: LineSpan,
        old_text: String,
        new_text: String,
        confidence: f32,
    },
    Move {
        node_kind: String,
        name: Option<String>,
        left_span: Span,
        right_span: Span,
        left_lines: LineSpan,
        right_lines: LineSpan,
        confidence: f32,
        renamed_to: Option<String>,
    },
    Reorder {
        container_kind: String,
        left_span: Span,
        right_span: Span,
        items_reordered: usize,
    },
    RenameSymbol {
        old_name: String,
        new_name: String,
        occurrences: u32,
        scope: String,
        confidence: f32,
    },
    ExtractFunction {
        from_decl: String,
        extracted_name: String,
        source_span: Span,
        target_span: Span,
        confidence: f32,
    },
}

/// Lossless byte-level patch operation.
/// Applying a sorted, non-overlapping sequence of [`TextEdit`]s to `old_source`
/// reconstructs `new_source` byte-for-byte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEdit {
    pub start: u32,
    pub end: u32,
    pub replacement: String,
}

/// Applies a sequence of [`TextEdit`]s to `old_source` and returns the reconstructed string.
pub fn apply_text_edits(
    old_source: &str,
    edits: &[TextEdit],
) -> Result<String, ReconstructionError> {
    let mut sorted: Vec<&TextEdit> = edits.iter().collect();
    sorted.sort_by_key(|e| (e.start, e.end));

    let mut out = String::with_capacity(old_source.len());
    let mut cursor: u32 = 0;

    for e in sorted {
        if e.start < cursor {
            return Err(ReconstructionError::OverlappingEdit {
                offset: e.start,
                prev_end: cursor,
            });
        }
        if e.end < e.start || (e.end as usize) > old_source.len() {
            return Err(ReconstructionError::OutOfBounds {
                start: e.start,
                end: e.end,
                len: old_source.len(),
            });
        }
        if !old_source.is_char_boundary(e.start as usize) {
            return Err(ReconstructionError::InvalidCharBoundary { offset: e.start });
        }
        if !old_source.is_char_boundary(e.end as usize) {
            return Err(ReconstructionError::InvalidCharBoundary { offset: e.end });
        }
        out.push_str(&old_source[cursor as usize..e.start as usize]);
        out.push_str(&e.replacement);
        cursor = e.end;
    }
    out.push_str(&old_source[cursor as usize..]);
    Ok(out)
}

/// Verifies the fundamental reconstruction invariant: `apply(old, edits) == new`.
pub fn verify_reconstruction(
    old_source: &str,
    new_source: &str,
    edits: &[TextEdit],
) -> Result<(), ReconstructionError> {
    let actual = apply_text_edits(old_source, edits)?;
    if actual != new_source {
        return Err(ReconstructionError::Mismatch {
            actual: actual.len(),
            expected: new_source.len(),
        });
    }
    Ok(())
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DiffStats {
    pub left_nodes: usize,
    pub right_nodes: usize,
    pub matched_nodes: usize,
    pub inserted_nodes: usize,
    pub deleted_nodes: usize,
    pub updated_nodes: usize,
    pub moved_blocks: usize,
    pub renamed_symbols: usize,
    pub ambiguous_matches: usize,
    pub left_parse_errors: u32,
    pub right_parse_errors: u32,
    pub used_fallback_parser: bool,
    pub elapsed_micros: u64,
    pub reconstruction_verified: bool,
    pub algorithm_strategy: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AmbiguityRecord {
    pub node_kind: String,
    pub left_span: Span,
    pub chosen_right_span: Span,
    pub score: f32,
    pub candidate_count: u16,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileDiffResult {
    pub schema_version: String,
    pub left_path: String,
    pub right_path: String,
    pub language: String,
    pub identical: bool,
    pub ops: Vec<EditOp>,
    pub text_edits: Vec<TextEdit>,
    pub ambiguities: Vec<AmbiguityRecord>,
    pub stats: DiffStats,
}
