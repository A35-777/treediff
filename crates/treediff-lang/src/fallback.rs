use treediff_core::{NodeFlags, NodeId, Span, SyntaxTree};

/// Tokenizes or structurally recovers arbitrary/malformed source ranges and appends them under `parent`.
/// Multi-line `ERROR` spans are recovered into `statement` / `brace_block` / `paren_group` subtrees
/// so sibling syntax inside a broken region stays structurally comparable.
pub fn tokenize_into(tree: &mut SyntaxTree, parent: NodeId, range: Span) {
    let src = std::mem::take(&mut tree.source);
    let s = (range.start as usize).min(src.len());
    let e = (range.end as usize).min(src.len()).max(s);
    if src[s..e].contains('\n') {
        recover_structured_slice(tree, &src, parent, s, e);
    } else {
        tokenize_slice_into(tree, &src, parent, range);
    }
    tree.source = src;
}

fn recover_structured_slice(
    tree: &mut SyntaxTree,
    src: &str,
    root_parent: NodeId,
    start: usize,
    end: usize,
) {
    let bytes = src.as_bytes();
    let mut stack: Vec<(NodeId, u8)> = vec![(root_parent, 0)];
    let mut i = start;
    let mut seg_start = start;

    let flush = |tree: &mut SyntaxTree, parent: NodeId, s: usize, e: usize| {
        if s < e && !src[s..e].trim().is_empty() {
            let stmt = tree.alloc_node(
                "error_statement",
                "",
                "",
                Span::new(s as u32, e as u32),
                NodeFlags::IS_NAMED.union(NodeFlags::IS_ERROR),
            );
            tree.append_child(parent, stmt);
            tokenize_slice_into(tree, src, stmt, Span::new(s as u32, e as u32));
        }
    };

    while i < end {
        let b = bytes[i];
        match b {
            b'{' | b'(' | b'[' => {
                let p = stack.last().unwrap().0;
                flush(tree, p, seg_start, i);
                let (kind, close) = match b {
                    b'{' => ("error_brace_block", b'}'),
                    b'(' => ("error_paren_group", b')'),
                    _ => ("error_bracket_group", b']'),
                };
                let blk = tree.alloc_node(
                    kind,
                    "",
                    "",
                    Span::new(i as u32, (i + 1) as u32),
                    NodeFlags::IS_NAMED.union(NodeFlags::IS_ERROR),
                );
                tree.append_child(p, blk);
                if stack.len() < 128 {
                    stack.push((blk, close));
                }
                i += 1;
                seg_start = i;
            }
            b'}' | b')' | b']' => {
                let p = stack.last().unwrap().0;
                flush(tree, p, seg_start, i);
                if stack.len() > 1 && stack.last().unwrap().1 == b {
                    let (blk, _) = stack.pop().unwrap();
                    tree.nodes[blk.index()].span.end = (i + 1) as u32;
                }
                i += 1;
                seg_start = i;
            }
            b'\n' | b';' => {
                let p = stack.last().unwrap().0;
                flush(tree, p, seg_start, i);
                i += 1;
                seg_start = i;
            }
            _ => i += 1,
        }
    }
    let p = stack.last().unwrap().0;
    flush(tree, p, seg_start, end);
    while stack.len() > 1 {
        let (blk, _) = stack.pop().unwrap();
        tree.nodes[blk.index()].span.end = end as u32;
    }
}

fn tokenize_slice_into(tree: &mut SyntaxTree, src: &str, parent: NodeId, range: Span) {
    let bytes = src.as_bytes();
    let end = (range.end as usize).min(bytes.len());
    let mut i = (range.start as usize).min(end);

    while i < end {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        if b.is_ascii_alphabetic() || b == b'_' || !b.is_ascii() {
            i += 1;
            while i < end {
                let c = bytes[i];
                if c.is_ascii_alphanumeric() || c == b'_' || !c.is_ascii() {
                    i += 1;
                } else {
                    break;
                }
            }
            let text = &src[start..i];
            let (kind, flags) = if is_common_keyword(text) {
                ("kw_token", NodeFlags::IS_NAMED.union(NodeFlags::IS_LEAF))
            } else {
                (
                    "error_ident",
                    NodeFlags::IS_NAMED
                        .union(NodeFlags::IS_LEAF)
                        .union(NodeFlags::IS_IDENT),
                )
            };
            let n = tree.alloc_node(kind, "", text, Span::new(start as u32, i as u32), flags);
            tree.append_child(parent, n);
        } else if b.is_ascii_digit() {
            i += 1;
            while i < end
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            let text = &src[start..i];
            let flags = NodeFlags::IS_NAMED
                .union(NodeFlags::IS_LEAF)
                .union(NodeFlags::IS_LITERAL);
            let n = tree.alloc_node(
                "error_number",
                "",
                text,
                Span::new(start as u32, i as u32),
                flags,
            );
            tree.append_child(parent, n);
        } else if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            while i < end {
                if bytes[i] == b'\\' && i + 1 < end {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            let text = &src[start..i];
            let flags = NodeFlags::IS_NAMED
                .union(NodeFlags::IS_LEAF)
                .union(NodeFlags::IS_LITERAL);
            let n = tree.alloc_node(
                "error_string",
                "",
                text,
                Span::new(start as u32, i as u32),
                flags,
            );
            tree.append_child(parent, n);
        } else {
            i += 1;
            if i < end
                && matches!(
                    (b, bytes[i]),
                    (b'=', b'=')
                        | (b'!', b'=')
                        | (b'<', b'=')
                        | (b'>', b'=')
                        | (b'-', b'>')
                        | (b'=', b'>')
                        | (b':', b':')
                        | (b'&', b'&')
                        | (b'|', b'|')
                )
            {
                i += 1;
            }
            let text = &src[start..i];
            let n = tree.alloc_node(
                "error_punct",
                "",
                text,
                Span::new(start as u32, i as u32),
                NodeFlags::IS_LEAF,
            );
            tree.append_child(parent, n);
        }
    }
}

/// Structural fallback parser for unsupported formats (SQL, Kotlin, Markdown, INI, etc.)
/// or files exceeding Tree-sitter complexity limits.
/// Builds a hierarchy using balanced delimiters (`{}`, `()`, `[]`) and line statements.
pub fn parse_structural_fallback(language_name: &str, source: String) -> SyntaxTree {
    let total_len = source.len() as u32;
    let mut tree = SyntaxTree::new(language_name, String::new());
    tree.used_fallback_parser = true;
    let root = tree.alloc_node(
        "document",
        "",
        "",
        Span::new(0, total_len),
        NodeFlags::IS_NAMED.union(NodeFlags::IS_BLOCK),
    );
    tree.root = root;

    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut stack: Vec<(NodeId, u8)> = vec![(root, 0)];
    let mut i = 0usize;
    let mut line_start = 0usize;

    let flush_span = |tree: &mut SyntaxTree, src: &str, parent: NodeId, s: usize, e: usize| {
        if s < e && !src[s..e].trim().is_empty() {
            let stmt = tree.alloc_node(
                "statement",
                "",
                "",
                Span::new(s as u32, e as u32),
                NodeFlags::IS_NAMED,
            );
            tree.append_child(parent, stmt);
            tokenize_slice_into(tree, src, stmt, Span::new(s as u32, e as u32));
        }
    };

    while i < len {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let q = b;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if (b == b'/' && i + 1 < len && bytes[i + 1] == b'/') || b == b'#' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        match b {
            b'{' | b'(' | b'[' => {
                let parent = stack.last().unwrap().0;
                flush_span(&mut tree, &source, parent, line_start, i);
                let kind = match b {
                    b'{' => "brace_block",
                    b'(' => "paren_group",
                    _ => "bracket_group",
                };
                let close = match b {
                    b'{' => b'}',
                    b'(' => b')',
                    _ => b']',
                };
                let flags = if b == b'{' {
                    NodeFlags::IS_NAMED.union(NodeFlags::IS_BLOCK)
                } else {
                    NodeFlags::IS_NAMED
                };
                let blk = tree.alloc_node(kind, "", "", Span::new(i as u32, i as u32 + 1), flags);
                tree.append_child(parent, blk);
                if stack.len() < 512 {
                    stack.push((blk, close));
                }
                i += 1;
                line_start = i;
            }
            b'}' | b')' | b']' => {
                let cur_parent = stack.last().unwrap().0;
                flush_span(&mut tree, &source, cur_parent, line_start, i);
                if stack.len() > 1 && stack.last().unwrap().1 == b {
                    let (blk, _) = stack.pop().unwrap();
                    tree.nodes[blk.index()].span.end = (i + 1) as u32;
                }
                i += 1;
                line_start = i;
            }
            b'\n' | b';' => {
                let parent = stack.last().unwrap().0;
                flush_span(&mut tree, &source, parent, line_start, i);
                i += 1;
                line_start = i;
            }
            _ => {
                i += 1;
            }
        }
    }
    let parent = stack.last().unwrap().0;
    flush_span(&mut tree, &source, parent, line_start, len);
    while stack.len() > 1 {
        let (blk, _) = stack.pop().unwrap();
        tree.nodes[blk.index()].span.end = total_len;
    }
    tree.source = source;
    tree.lines = treediff_core::LineIndex::new(&tree.source);
    tree.finalize_hashes();
    tree
}

fn is_common_keyword(s: &str) -> bool {
    matches!(
        s,
        "fn" | "def"
            | "function"
            | "func"
            | "class"
            | "struct"
            | "enum"
            | "impl"
            | "trait"
            | "interface"
            | "if"
            | "else"
            | "elif"
            | "for"
            | "while"
            | "loop"
            | "match"
            | "switch"
            | "case"
            | "return"
            | "let"
            | "const"
            | "var"
            | "mut"
            | "pub"
            | "public"
            | "private"
            | "import"
            | "from"
            | "use"
            | "package"
            | "select"
            | "where"
            | "true"
            | "false"
            | "null"
            | "None"
            | "nil"
    )
}
