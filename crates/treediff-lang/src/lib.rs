pub mod fallback;
pub mod registry;

pub use registry::LanguageId;

use std::path::Path;
use thiserror::Error;
use tree_sitter::Parser;
use treediff_core::{NodeFlags, NodeId, Span, SyntaxTree};

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("input size {size} bytes exceeds safety limit {limit} bytes")]
    InputTooLarge { size: usize, limit: usize },
    #[error("tree-sitter failed to configure language {0}")]
    LanguageConfig(String),
    #[error("tree-sitter parse failed or timed out")]
    ParseFailed,
}

#[derive(Clone, Copy, Debug)]
pub struct ParseConfig {
    /// Maximum file size in bytes accepted for Tree-sitter parsing (default: 16 MiB).
    pub max_bytes: usize,
    /// Maximum AST depth copied into the arena (default: 1024).
    pub max_depth: usize,
    /// Optional timeout per parse in microseconds (0 = no timeout).
    pub timeout_micros: u64,
}

impl Default for ParseConfig {
    fn default() -> Self {
        Self {
            max_bytes: 16 * 1024 * 1024,
            max_depth: 1024,
            timeout_micros: 0,
        }
    }
}

pub fn parse_source(
    source: String,
    path: Option<&Path>,
    forced_lang: Option<LanguageId>,
    config: ParseConfig,
) -> Result<SyntaxTree, ParseError> {
    if source.len() > config.max_bytes {
        return Err(ParseError::InputTooLarge {
            size: source.len(),
            limit: config.max_bytes,
        });
    }

    let lang = forced_lang.unwrap_or_else(|| LanguageId::detect(path, &source));
    let Some(ts_lang) = lang.ts_language() else {
        return Ok(fallback::parse_structural_fallback(lang.as_str(), source));
    };

    let mut parser = Parser::new();
    parser
        .set_language(&ts_lang)
        .map_err(|_| ParseError::LanguageConfig(lang.as_str().to_string()))?;
    if config.timeout_micros > 0 {
        #[allow(deprecated)]
        parser.set_timeout_micros(config.timeout_micros);
    }

    let Some(ts_tree) = parser.parse(&source, None) else {
        // Timeout or cancellation -> fallback structural parser preserves availability
        return Ok(fallback::parse_structural_fallback(lang.as_str(), source));
    };

    let mut out = SyntaxTree::new(lang.as_str(), source);
    build_arena_from_ts(&ts_tree, &mut out, config.max_depth);
    out.finalize_hashes();
    Ok(out)
}

/// Iterative TreeCursor -> Arena CST conversion (no recursion stack overflow risk).
fn build_arena_from_ts(ts_tree: &tree_sitter::Tree, out: &mut SyntaxTree, max_depth: usize) {
    let mut cursor = ts_tree.walk();

    struct Frame {
        arena_id: NodeId,
        entered_children: bool,
    }

    let root_ts = cursor.node();
    let root_flags = classify_node(root_ts);
    let root_id = out.alloc_node(
        root_ts.kind(),
        "",
        "",
        Span::new(root_ts.start_byte() as u32, root_ts.end_byte() as u32),
        root_flags,
    );
    out.root = root_id;

    let mut stack = Vec::with_capacity(64);
    stack.push(Frame {
        arena_id: root_id,
        entered_children: false,
    });

    while !stack.is_empty() {
        let stack_len = stack.len();
        let (arena_id, entered_children) = {
            let top = stack.last_mut().unwrap();
            let was = top.entered_children;
            top.entered_children = true;
            (top.arena_id, was)
        };
        if !entered_children {
            let ts_node = cursor.node();
            // If this is an ERROR node with no structural children, recover tokens inside its span
            if ts_node.is_error() && ts_node.child_count() == 0 {
                let span = Span::new(ts_node.start_byte() as u32, ts_node.end_byte() as u32);
                fallback::tokenize_into(out, arena_id, span);
                continue;
            }
            if stack_len < max_depth && cursor.goto_first_child() {
                let child = cursor.node();
                let field = cursor.field_name().unwrap_or("");
                let child_id = alloc_ts_node(out, child, field);
                out.append_child(arena_id, child_id);
                stack.push(Frame {
                    arena_id: child_id,
                    entered_children: false,
                });
                continue;
            }
        }

        // Done with current node's children; move to sibling or pop
        if stack.len() == 1 {
            break;
        }
        if cursor.goto_next_sibling() {
            stack.pop();
            let parent_id = stack.last().unwrap().arena_id;
            let sib = cursor.node();
            let field = cursor.field_name().unwrap_or("");
            let sib_id = alloc_ts_node(out, sib, field);
            out.append_child(parent_id, sib_id);
            stack.push(Frame {
                arena_id: sib_id,
                entered_children: false,
            });
        } else {
            cursor.goto_parent();
            stack.pop();
        }
    }
}

fn alloc_ts_node(out: &mut SyntaxTree, node: tree_sitter::Node<'_>, field: &str) -> NodeId {
    let flags = classify_node(node);
    let span = Span::new(node.start_byte() as u32, node.end_byte() as u32);
    out.alloc_span_node(node.kind(), field, span, node.child_count() == 0, flags)
}

fn classify_node(node: tree_sitter::Node<'_>) -> NodeFlags {
    let mut f = NodeFlags::NONE;
    if node.is_named() {
        f.insert(NodeFlags::IS_NAMED);
    }
    if node.child_count() == 0 {
        f.insert(NodeFlags::IS_LEAF);
    }
    if node.is_error() {
        f.insert(NodeFlags::IS_ERROR);
    }
    if node.is_missing() {
        f.insert(NodeFlags::IS_MISSING);
    }
    let kind = node.kind();
    if is_ident_kind(kind) {
        f.insert(NodeFlags::IS_IDENT);
    }
    if is_literal_kind(kind) {
        f.insert(NodeFlags::IS_LITERAL);
    }
    if is_decl_kind(kind) {
        f.insert(NodeFlags::IS_DECL);
    }
    if is_block_kind(kind) {
        f.insert(NodeFlags::IS_BLOCK);
    }
    if is_comment_kind(kind) {
        f.insert(NodeFlags::IS_COMMENT);
    }
    if is_control_flow_kind(kind) {
        f.insert(NodeFlags::IS_CONTROL_FLOW);
    }
    if is_call_kind(kind) {
        f.insert(NodeFlags::IS_CALL);
    }
    if is_unordered_container_kind(kind) {
        f.insert(NodeFlags::IS_UNORDERED_CONTAINER);
    }
    f
}

fn is_ident_kind(k: &str) -> bool {
    matches!(
        k,
        "identifier"
            | "type_identifier"
            | "field_identifier"
            | "property_identifier"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern"
            | "package_identifier"
            | "label"
            | "variable_name"
            | "constant"
            | "symbol"
            | "lifetime"
    )
}

fn is_literal_kind(k: &str) -> bool {
    matches!(
        k,
        "integer_literal"
            | "float_literal"
            | "string_literal"
            | "raw_string_literal"
            | "char_literal"
            | "boolean_literal"
            | "string"
            | "string_content"
            | "number"
            | "integer"
            | "float"
            | "true"
            | "false"
            | "null"
            | "none"
            | "nil"
            | "decimal_integer_literal"
            | "hex_integer_literal"
            | "interpreted_string_literal"
            | "int_literal"
    )
}

fn is_decl_kind(k: &str) -> bool {
    matches!(
        k,
        "function_item"
            | "function_definition"
            | "function_declaration"
            | "async_function_declaration"
            | "method_declaration"
            | "method_definition"
            | "arrow_function"
            | "struct_item"
            | "enum_item"
            | "impl_item"
            | "trait_item"
            | "mod_item"
            | "class_definition"
            | "class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "type_item"
            | "type_declaration"
            | "const_item"
            | "static_item"
            | "FnDecl"
            | "VarDecl"
            | "function_signature"
            | "method"
            | "singleton_method"
            | "module"
            | "pair"
    )
}

fn is_block_kind(k: &str) -> bool {
    matches!(
        k,
        "block"
            | "statement_block"
            | "compound_statement"
            | "declaration_list"
            | "field_declaration_list"
            | "enum_variant_list"
            | "source_file"
            | "program"
            | "module"
            | "translation_unit"
            | "document"
            | "suite"
    )
}

fn is_comment_kind(k: &str) -> bool {
    k.contains("comment")
}

fn is_control_flow_kind(k: &str) -> bool {
    matches!(
        k,
        "if_expression"
            | "if_statement"
            | "else_clause"
            | "for_expression"
            | "for_statement"
            | "while_expression"
            | "while_statement"
            | "loop_expression"
            | "match_expression"
            | "switch_statement"
            | "return_statement"
            | "return_expression"
            | "try_statement"
            | "catch_clause"
    )
}

fn is_call_kind(k: &str) -> bool {
    matches!(
        k,
        "call_expression" | "call" | "method_invocation" | "macro_invocation" | "function_call"
    )
}

fn is_unordered_container_kind(k: &str) -> bool {
    matches!(k, "object" | "block_mapping")
}
