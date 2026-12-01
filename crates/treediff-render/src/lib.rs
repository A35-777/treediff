use std::fmt::Write;
use treediff_core::{EditOp, FileDiffResult};
use treediff_repo::{FileChangeKind, RepoDiffResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Inline,
    SideBySide,
    Unified,
    Summary,
    Json,
    Patch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderOptions {
    pub format: OutputFormat,
    pub use_color: bool,
    pub width: usize,
    pub show_stats: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            format: OutputFormat::Inline,
            use_color: false,
            width: 120,
            show_stats: true,
        }
    }
}

struct Palette {
    reset: &'static str,
    bold: &'static str,
    dim: &'static str,
    red: &'static str,
    green: &'static str,
    yellow: &'static str,
    cyan: &'static str,
    magenta: &'static str,
}

impl Palette {
    fn new(color: bool) -> Self {
        if color {
            Self {
                reset: "\x1b[0m",
                bold: "\x1b[1m",
                dim: "\x1b[2m",
                red: "\x1b[31m",
                green: "\x1b[32m",
                yellow: "\x1b[33m",
                cyan: "\x1b[36m",
                magenta: "\x1b[35m",
            }
        } else {
            Self {
                reset: "",
                bold: "",
                dim: "",
                red: "",
                green: "",
                yellow: "",
                cyan: "",
                magenta: "",
            }
        }
    }
}

pub fn render_file_diff(
    result: &FileDiffResult,
    left_src: &str,
    right_src: &str,
    opts: RenderOptions,
) -> String {
    match opts.format {
        OutputFormat::Json => serde_json::to_string_pretty(result)
            .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}")),
        OutputFormat::Patch => serde_json::to_string_pretty(&result.text_edits)
            .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}")),
        OutputFormat::Summary => render_summary(result, opts.use_color),
        OutputFormat::Unified => render_unified(result, left_src, right_src, opts.use_color),
        OutputFormat::SideBySide => {
            render_side_by_side(result, left_src, right_src, opts.width, opts.use_color)
        }
        OutputFormat::Inline => render_inline(result, left_src, right_src, opts),
    }
}

pub fn render_repo_diff(repo: &RepoDiffResult, opts: RenderOptions) -> String {
    if opts.format == OutputFormat::Json {
        return serde_json::to_string_pretty(repo)
            .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"));
    }

    let p = Palette::new(opts.use_color);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{}{}Treediff Repository Summary{}: {} -> {} ({}/{} files changed)",
        p.bold,
        p.cyan,
        p.reset,
        repo.left_label,
        repo.right_label,
        repo.total_files_changed,
        repo.total_files_compared
    );

    if !repo.cross_file_moves.is_empty() {
        let _ = writeln!(
            out,
            "\n{}Cross-File Structural Moves ({}):{}",
            p.bold,
            repo.cross_file_moves.len(),
            p.reset
        );
        for m in &repo.cross_file_moves {
            let rename_note = match &m.renamed_to {
                Some(new_n) => format!(" -> renamed `{new_n}`"),
                None => String::new(),
            };
            let _ = writeln!(
                out,
                "  {}[CROSS-MOVE]{} {} `{}`{} : {}:L{}-{} -> {}:L{}-{} (conf {:.2})",
                p.magenta,
                p.reset,
                m.node_kind,
                m.name,
                rename_note,
                m.from_file,
                m.left_lines.start_line,
                m.left_lines.end_line,
                m.to_file,
                m.right_lines.start_line,
                m.right_lines.end_line,
                m.confidence
            );
        }
    }

    for entry in &repo.files {
        let badge = match entry.change {
            FileChangeKind::Added => format!("{}[ADDED]{}", p.green, p.reset),
            FileChangeKind::Deleted => format!("{}[DELETED]{}", p.red, p.reset),
            FileChangeKind::Modified => format!("{}[MODIFIED]{}", p.yellow, p.reset),
            FileChangeKind::BinarySkipped => format!("{}[BINARY]{}", p.dim, p.reset),
        };
        let _ = writeln!(out, "\n{} {}", badge, entry.relative_path);
        if let Some(d) = &entry.diff {
            if opts.format == OutputFormat::Summary || d.ops.len() > 40 {
                out.push_str(&render_summary(d, opts.use_color));
            } else {
                for op in &d.ops {
                    write_op_line(&mut out, op, &p);
                }
            }
        }
    }
    out
}

fn render_summary(result: &FileDiffResult, use_color: bool) -> String {
    let p = Palette::new(use_color);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{}{}{} -> {} [{}]{}",
        p.bold, result.left_path, p.reset, result.right_path, result.language, p.reset
    );
    if result.identical {
        let _ = writeln!(
            out,
            "  {}No structural or textual changes.{}",
            p.dim, p.reset
        );
        return out;
    }
    let _ = writeln!(
        out,
        "  {}nodes:{} {}->{} | {}matched:{} {} | {}moves:{} {} | {}renames:{} {} | {}updates:{} {} | {}ins:{} {} | {}del:{} {} | {}verified:{} {} | {}time:{} {}us",
        p.dim,
        p.reset,
        result.stats.left_nodes,
        result.stats.right_nodes,
        p.dim,
        p.reset,
        result.stats.matched_nodes,
        p.magenta,
        p.reset,
        result.stats.moved_blocks,
        p.cyan,
        p.reset,
        result.stats.renamed_symbols,
        p.yellow,
        p.reset,
        result.stats.updated_nodes,
        p.green,
        p.reset,
        result.stats.inserted_nodes,
        p.red,
        p.reset,
        result.stats.deleted_nodes,
        p.dim,
        p.reset,
        result.stats.reconstruction_verified,
        p.dim,
        p.reset,
        result.stats.elapsed_micros
    );
    for op in &result.ops {
        write_op_line(&mut out, op, &p);
    }
    if !result.ambiguities.is_empty() {
        let _ = writeln!(
            out,
            "  {}Ambiguous matches ({}):{}",
            p.yellow,
            result.ambiguities.len(),
            p.reset
        );
        for a in &result.ambiguities {
            let _ = writeln!(
                out,
                "    - {} ({} candidates, score {:.2}): {}",
                a.node_kind, a.candidate_count, a.score, a.reason
            );
        }
    }
    out
}

fn render_inline(
    result: &FileDiffResult,
    left_src: &str,
    right_src: &str,
    opts: RenderOptions,
) -> String {
    let p = Palette::new(opts.use_color);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{}=== {} -> {} ({}) ==={}",
        p.bold, result.left_path, result.right_path, result.language, p.reset
    );
    if result.identical {
        let _ = writeln!(out, "{}No changes.{}", p.dim, p.reset);
        return out;
    }

    // Semantic intelligence section first
    let semantic_ops: Vec<&EditOp> = result
        .ops
        .iter()
        .filter(|op| {
            matches!(
                op,
                EditOp::Move { .. }
                    | EditOp::RenameSymbol { .. }
                    | EditOp::ExtractFunction { .. }
                    | EditOp::Reorder { .. }
            )
        })
        .collect();
    if !semantic_ops.is_empty() {
        let _ = writeln!(out, "{}Structural Intelligence:{}", p.cyan, p.reset);
        for op in semantic_ops {
            write_op_line(&mut out, op, &p);
        }
    }

    // Line-context hunks annotated with structural op details
    let diff = similar::TextDiff::from_lines(left_src, right_src);
    for group in diff.grouped_ops(3) {
        let (mut l_start, mut r_start) = (0usize, 0usize);
        if let Some(first) = group.first() {
            l_start = first.old_range().start + 1;
            r_start = first.new_range().start + 1;
        }
        let _ = writeln!(
            out,
            "{}@@ -L{} +L{} @@{}",
            p.cyan, l_start, r_start, p.reset
        );
        for op in group {
            for change in diff.iter_changes(&op) {
                let (prefix, color) = match change.tag() {
                    similar::ChangeTag::Delete => ("-", p.red),
                    similar::ChangeTag::Insert => ("+", p.green),
                    similar::ChangeTag::Equal => (" ", p.dim),
                };
                let ln = change
                    .old_index()
                    .or(change.new_index())
                    .map(|i| format!("{:>4}", i + 1))
                    .unwrap_or_else(|| "    ".to_string());
                let line = change.value().trim_end_matches(['\r', '\n']);
                let _ = writeln!(out, "{}{} {} {}{}", color, ln, prefix, line, p.reset);
            }
        }
    }

    if opts.show_stats {
        let _ = writeln!(
            out,
            "{}[strategy={} | nodes={}->{} | matched={} | moves={} | renames={} | verified={} | {}us]{}",
            p.dim,
            result.stats.algorithm_strategy,
            result.stats.left_nodes,
            result.stats.right_nodes,
            result.stats.matched_nodes,
            result.stats.moved_blocks,
            result.stats.renamed_symbols,
            result.stats.reconstruction_verified,
            result.stats.elapsed_micros,
            p.reset
        );
    }
    out
}

fn render_unified(
    result: &FileDiffResult,
    left_src: &str,
    right_src: &str,
    use_color: bool,
) -> String {
    let p = Palette::new(use_color);
    let diff = similar::TextDiff::from_lines(left_src, right_src);
    let unified = diff
        .unified_diff()
        .context_radius(3)
        .header(&result.left_path, &result.right_path)
        .to_string();
    let mut out = String::new();
    for op in &result.ops {
        if matches!(
            op,
            EditOp::Move { .. } | EditOp::RenameSymbol { .. } | EditOp::ExtractFunction { .. }
        ) {
            let _ = write!(out, "# ");
            write_op_line(&mut out, op, &p);
        }
    }
    out.push_str(&unified);
    out
}

fn render_side_by_side(
    result: &FileDiffResult,
    left_src: &str,
    right_src: &str,
    width: usize,
    use_color: bool,
) -> String {
    let p = Palette::new(use_color);
    let col_w = width.saturating_sub(15) / 2;
    let col_w = col_w.max(24);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{}{:<w$} | {:<w$}{}",
        p.bold,
        result.left_path,
        result.right_path,
        p.reset,
        w = col_w + 5
    );
    let diff = similar::TextDiff::from_lines(left_src, right_src);
    for op in diff.ops() {
        match op {
            similar::DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                // Show context around changes only if file is large
                let l_lines: Vec<&str> = left_src.lines().collect();
                let r_lines: Vec<&str> = right_src.lines().collect();
                for k in 0..*len {
                    if *len > 8 && k >= 2 && k + 2 < *len {
                        if k == 2 {
                            let _ = writeln!(
                                out,
                                "{}  ... ({} unchanged lines) ...{}",
                                p.dim,
                                len - 4,
                                p.reset
                            );
                        }
                        continue;
                    }
                    let lt = l_lines.get(old_index + k).copied().unwrap_or("");
                    let rt = r_lines.get(new_index + k).copied().unwrap_or("");
                    let _ = writeln!(
                        out,
                        "{}{:>4} {:<w$} | {:>4} {:<w$}{}",
                        p.dim,
                        old_index + k + 1,
                        trunc_pad(lt, col_w),
                        new_index + k + 1,
                        trunc_pad(rt, col_w),
                        p.reset,
                        w = col_w
                    );
                }
            }
            similar::DiffOp::Delete {
                old_index, old_len, ..
            } => {
                let l_lines: Vec<&str> = left_src.lines().collect();
                for k in 0..*old_len {
                    let lt = l_lines.get(old_index + k).copied().unwrap_or("");
                    let _ = writeln!(
                        out,
                        "{}{:>4} {:<w$}{} < {:>4} {:<w$}",
                        p.red,
                        old_index + k + 1,
                        trunc_pad(lt, col_w),
                        p.reset,
                        "",
                        "",
                        w = col_w
                    );
                }
            }
            similar::DiffOp::Insert {
                new_index, new_len, ..
            } => {
                let r_lines: Vec<&str> = right_src.lines().collect();
                for k in 0..*new_len {
                    let rt = r_lines.get(new_index + k).copied().unwrap_or("");
                    let _ = writeln!(
                        out,
                        "{:>4} {:<w$} > {}{:>4} {:<w$}{}",
                        "",
                        "",
                        p.green,
                        new_index + k + 1,
                        trunc_pad(rt, col_w),
                        p.reset,
                        w = col_w
                    );
                }
            }
            similar::DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                let l_lines: Vec<&str> = left_src.lines().collect();
                let r_lines: Vec<&str> = right_src.lines().collect();
                let max_len = (*old_len).max(*new_len);
                for k in 0..max_len {
                    let (ln, lt) = if k < *old_len {
                        (
                            format!("{:>4}", old_index + k + 1),
                            l_lines.get(old_index + k).copied().unwrap_or(""),
                        )
                    } else {
                        ("    ".to_string(), "")
                    };
                    let (rn, rt) = if k < *new_len {
                        (
                            format!("{:>4}", new_index + k + 1),
                            r_lines.get(new_index + k).copied().unwrap_or(""),
                        )
                    } else {
                        ("    ".to_string(), "")
                    };
                    let _ = writeln!(
                        out,
                        "{}{} {:<w$}{} ~ {}{} {:<w$}{}",
                        p.yellow,
                        ln,
                        trunc_pad(lt, col_w),
                        p.reset,
                        p.yellow,
                        rn,
                        trunc_pad(rt, col_w),
                        p.reset,
                        w = col_w
                    );
                }
            }
        }
    }
    out
}

fn write_op_line(out: &mut String, op: &EditOp, p: &Palette) {
    match op {
        EditOp::Move {
            node_kind,
            name,
            left_lines,
            right_lines,
            confidence,
            renamed_to,
            ..
        } => {
            let n = name.as_deref().unwrap_or("<anonymous>");
            let ren = renamed_to
                .as_deref()
                .map(|r| format!(" (renamed -> `{r}`)"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "  {}[MOVE]{} {} `{}`{}: L{}-{} -> L{}-{} (conf {:.2})",
                p.magenta,
                p.reset,
                node_kind,
                n,
                ren,
                left_lines.start_line,
                left_lines.end_line,
                right_lines.start_line,
                right_lines.end_line,
                confidence
            );
        }
        EditOp::RenameSymbol {
            old_name,
            new_name,
            occurrences,
            confidence,
            ..
        } => {
            let _ = writeln!(
                out,
                "  {}[RENAME]{} `{}` -> `{}` ({} occurrences, conf {:.2})",
                p.cyan, p.reset, old_name, new_name, occurrences, confidence
            );
        }
        EditOp::ExtractFunction {
            from_decl,
            extracted_name,
            source_span,
            target_span,
            confidence,
        } => {
            let _ = writeln!(
                out,
                "  {}[EXTRACT]{} `{}` -> new `{}` ({}..{} -> {}..{}, conf {:.2})",
                p.cyan,
                p.reset,
                from_decl,
                extracted_name,
                source_span.start,
                source_span.end,
                target_span.start,
                target_span.end,
                confidence
            );
        }
        EditOp::Update {
            node_kind,
            left_lines,
            old_text,
            new_text,
            ..
        } => {
            let _ = writeln!(
                out,
                "  {}[UPDATE]{} {} L{}: `{}` -> `{}`",
                p.yellow, p.reset, node_kind, left_lines.start_line, old_text, new_text
            );
        }
        EditOp::Insert {
            node_kind,
            right_lines,
            preview,
            ..
        } => {
            let _ = writeln!(
                out,
                "  {}[INSERT]{} {} L{}-{}: {}",
                p.green, p.reset, node_kind, right_lines.start_line, right_lines.end_line, preview
            );
        }
        EditOp::Delete {
            node_kind,
            left_lines,
            preview,
            ..
        } => {
            let _ = writeln!(
                out,
                "  {}[DELETE]{} {} L{}-{}: {}",
                p.red, p.reset, node_kind, left_lines.start_line, left_lines.end_line, preview
            );
        }
        EditOp::Reorder {
            container_kind,
            items_reordered,
            ..
        } => {
            let _ = writeln!(
                out,
                "  {}[REORDER]{} {} ({} items)",
                p.magenta, p.reset, container_kind, items_reordered
            );
        }
    }
}

fn trunc_pad(s: &str, max: usize) -> String {
    let clean: String = s.chars().map(|c| if c == '\t' { ' ' } else { c }).collect();
    let count = clean.chars().count();
    if count <= max {
        clean
    } else {
        let mut t: String = clean.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}
