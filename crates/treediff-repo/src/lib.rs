use ignore::WalkBuilder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;
use treediff_core::{FileDiffResult, LineSpan, NodeFlags, NodeId, SCHEMA_VERSION, SyntaxTree};
use treediff_lang::{LanguageId, ParseConfig, ParseError, parse_source};
use treediff_match::{MatchConfig, diff_trees};

#[derive(Debug, Error)]
pub enum RepoError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("parse error: {0}")]
    Parse(#[from] ParseError),
    #[error("git command failed: {0}")]
    Git(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeKind {
    Modified,
    Added,
    Deleted,
    BinarySkipped,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepoFileEntry {
    pub relative_path: String,
    pub change: FileChangeKind,
    pub diff: Option<FileDiffResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CrossFileMove {
    pub from_file: String,
    pub to_file: String,
    pub node_kind: String,
    pub name: String,
    pub renamed_to: Option<String>,
    pub left_lines: LineSpan,
    pub right_lines: LineSpan,
    pub confidence: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepoDiffResult {
    pub schema_version: String,
    pub left_label: String,
    pub right_label: String,
    pub files: Vec<RepoFileEntry>,
    pub cross_file_moves: Vec<CrossFileMove>,
    pub total_files_compared: usize,
    pub total_files_changed: usize,
}

#[derive(Clone, Debug, Default)]
pub struct RepoDiffOptions {
    pub parse_config: ParseConfig,
    pub match_config: MatchConfig,
    pub forced_lang: Option<LanguageId>,
    pub detect_cross_file_moves: bool,
}

struct FilePairInput {
    rel_path: String,
    left_path: String,
    right_path: String,
    left_bytes: Option<Vec<u8>>,
    right_bytes: Option<Vec<u8>>,
}

struct DeclSignature {
    file: String,
    kind: String,
    name: String,
    exact_hash: u64,
    alpha_hash: u64,
    subtree_size: u32,
    lines: LineSpan,
}

pub fn diff_directories(
    left_dir: &Path,
    right_dir: &Path,
    opts: &RepoDiffOptions,
) -> Result<RepoDiffResult, RepoError> {
    let left_map = collect_files(left_dir)?;
    let right_map = collect_files(right_dir)?;

    let mut all_paths: BTreeMap<String, (Option<PathBuf>, Option<PathBuf>)> = BTreeMap::new();
    for (rel, p) in left_map {
        all_paths.entry(rel).or_default().0 = Some(p);
    }
    for (rel, p) in right_map {
        all_paths.entry(rel).or_default().1 = Some(p);
    }

    let mut inputs = Vec::with_capacity(all_paths.len());
    for (rel, (lp, rp)) in all_paths {
        let lb = lp.as_ref().map(fs::read).transpose()?;
        let rb = rp.as_ref().map(fs::read).transpose()?;
        inputs.push(FilePairInput {
            left_path: lp
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| format!("a/{rel}")),
            right_path: rp
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| format!("b/{rel}")),
            rel_path: rel,
            left_bytes: lb,
            right_bytes: rb,
        });
    }

    diff_file_pairs(
        &left_dir.display().to_string(),
        &right_dir.display().to_string(),
        inputs,
        opts,
    )
}

pub fn diff_git_revisions(
    repo_root: &Path,
    rev_a: &str,
    rev_b: Option<&str>,
    opts: &RepoDiffOptions,
) -> Result<RepoDiffResult, RepoError> {
    let mut args = vec!["diff", "--raw", "-z", "--no-renames", rev_a];
    if let Some(b) = rev_b {
        args.push(b);
    }
    let out = Command::new("git")
        .current_dir(repo_root)
        .args(&args)
        .output()?;
    if !out.status.success() {
        return Err(RepoError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }

    let records = parse_git_raw_z(&out.stdout);
    let mut inputs = Vec::with_capacity(records.len());
    for (status, old_oid, new_oid, path) in records {
        let left_bytes = if status != 'A' && !is_zero_oid(&old_oid) {
            Some(git_cat_blob(repo_root, &old_oid)?)
        } else {
            None
        };
        let right_bytes = if status != 'D' {
            if let Some(b) = rev_b {
                let _ = b;
                if !is_zero_oid(&new_oid) {
                    Some(git_cat_blob(repo_root, &new_oid)?)
                } else {
                    None
                }
            } else {
                // Working tree
                let full = repo_root.join(&path);
                if full.is_file() {
                    Some(fs::read(full)?)
                } else {
                    None
                }
            }
        } else {
            None
        };

        inputs.push(FilePairInput {
            rel_path: path.clone(),
            left_path: format!("{rev_a}:{path}"),
            right_path: match rev_b {
                Some(b) => format!("{b}:{path}"),
                None => format!("worktree:{path}"),
            },
            left_bytes,
            right_bytes,
        });
    }

    diff_file_pairs(rev_a, rev_b.unwrap_or("WORKTREE"), inputs, opts)
}

fn diff_file_pairs(
    left_label: &str,
    right_label: &str,
    inputs: Vec<FilePairInput>,
    opts: &RepoDiffOptions,
) -> Result<RepoDiffResult, RepoError> {
    let total_files_compared = inputs.len();

    let results: Vec<(RepoFileEntry, Vec<DeclSignature>, Vec<DeclSignature>)> = inputs
        .into_par_iter()
        .map(|item| process_pair(item, opts))
        .collect();

    let mut files = Vec::with_capacity(results.len());
    let mut deleted_decls = Vec::new();
    let mut added_decls = Vec::new();

    for (entry, d_sigs, a_sigs) in results {
        let changed = match &entry.change {
            FileChangeKind::Added | FileChangeKind::Deleted => true,
            FileChangeKind::Modified => entry.diff.as_ref().is_some_and(|d| !d.identical),
            FileChangeKind::BinarySkipped => false,
        };
        if changed {
            files.push(entry);
            deleted_decls.extend(d_sigs);
            added_decls.extend(a_sigs);
        }
    }

    let cross_file_moves = if opts.detect_cross_file_moves {
        find_cross_file_moves(&deleted_decls, &added_decls)
    } else {
        Vec::new()
    };

    let total_files_changed = files.len();
    Ok(RepoDiffResult {
        schema_version: SCHEMA_VERSION.to_string(),
        left_label: left_label.to_string(),
        right_label: right_label.to_string(),
        files,
        cross_file_moves,
        total_files_compared,
        total_files_changed,
    })
}

fn process_pair(
    item: FilePairInput,
    opts: &RepoDiffOptions,
) -> (RepoFileEntry, Vec<DeclSignature>, Vec<DeclSignature>) {
    let path_obj = Path::new(&item.rel_path);
    match (item.left_bytes, item.right_bytes) {
        (Some(lb), Some(rb)) => {
            if is_binary(&lb) || is_binary(&rb) {
                return (
                    RepoFileEntry {
                        relative_path: item.rel_path,
                        change: FileChangeKind::BinarySkipped,
                        diff: None,
                    },
                    Vec::new(),
                    Vec::new(),
                );
            }
            if lb == rb {
                return (
                    RepoFileEntry {
                        relative_path: item.rel_path,
                        change: FileChangeKind::Modified,
                        diff: None,
                    },
                    Vec::new(),
                    Vec::new(),
                );
            }
            let ls = String::from_utf8_lossy(&lb).into_owned();
            let rs = String::from_utf8_lossy(&rb).into_owned();
            let Ok(lt) = parse_source(ls, Some(path_obj), opts.forced_lang, opts.parse_config)
            else {
                return (
                    RepoFileEntry {
                        relative_path: item.rel_path,
                        change: FileChangeKind::BinarySkipped,
                        diff: None,
                    },
                    Vec::new(),
                    Vec::new(),
                );
            };
            let Ok(rt) = parse_source(rs, Some(path_obj), opts.forced_lang, opts.parse_config)
            else {
                return (
                    RepoFileEntry {
                        relative_path: item.rel_path,
                        change: FileChangeKind::BinarySkipped,
                        diff: None,
                    },
                    Vec::new(),
                    Vec::new(),
                );
            };
            let res = diff_trees(
                &lt,
                &rt,
                &item.left_path,
                &item.right_path,
                opts.match_config.clone(),
            );
            let mut del_sigs = Vec::new();
            let mut add_sigs = Vec::new();
            if opts.detect_cross_file_moves {
                for op in &res.ops {
                    match op {
                        treediff_core::EditOp::Delete { left_span, .. } => {
                            collect_decl_in_span(&lt, &item.rel_path, *left_span, &mut del_sigs);
                        }
                        treediff_core::EditOp::Insert { right_span, .. } => {
                            collect_decl_in_span(&rt, &item.rel_path, *right_span, &mut add_sigs);
                        }
                        _ => {}
                    }
                }
            }
            (
                RepoFileEntry {
                    relative_path: item.rel_path,
                    change: FileChangeKind::Modified,
                    diff: Some(res),
                },
                del_sigs,
                add_sigs,
            )
        }
        (None, Some(rb)) => {
            if is_binary(&rb) {
                return (
                    RepoFileEntry {
                        relative_path: item.rel_path,
                        change: FileChangeKind::BinarySkipped,
                        diff: None,
                    },
                    Vec::new(),
                    Vec::new(),
                );
            }
            let rs = String::from_utf8_lossy(&rb).into_owned();
            let mut add_sigs = Vec::new();
            let diff = if let Ok(rt) =
                parse_source(rs, Some(path_obj), opts.forced_lang, opts.parse_config)
            {
                if opts.detect_cross_file_moves {
                    collect_all_decls(&rt, &item.rel_path, &mut add_sigs);
                }
                let lt = SyntaxTree::new(rt.language.clone(), String::new());
                Some(diff_trees(
                    &lt,
                    &rt,
                    "/dev/null",
                    &item.right_path,
                    opts.match_config.clone(),
                ))
            } else {
                None
            };
            (
                RepoFileEntry {
                    relative_path: item.rel_path,
                    change: FileChangeKind::Added,
                    diff,
                },
                Vec::new(),
                add_sigs,
            )
        }
        (Some(lb), None) => {
            if is_binary(&lb) {
                return (
                    RepoFileEntry {
                        relative_path: item.rel_path,
                        change: FileChangeKind::BinarySkipped,
                        diff: None,
                    },
                    Vec::new(),
                    Vec::new(),
                );
            }
            let ls = String::from_utf8_lossy(&lb).into_owned();
            let mut del_sigs = Vec::new();
            let diff = if let Ok(lt) =
                parse_source(ls, Some(path_obj), opts.forced_lang, opts.parse_config)
            {
                if opts.detect_cross_file_moves {
                    collect_all_decls(&lt, &item.rel_path, &mut del_sigs);
                }
                let rt = SyntaxTree::new(lt.language.clone(), String::new());
                Some(diff_trees(
                    &lt,
                    &rt,
                    &item.left_path,
                    "/dev/null",
                    opts.match_config.clone(),
                ))
            } else {
                None
            };
            (
                RepoFileEntry {
                    relative_path: item.rel_path,
                    change: FileChangeKind::Deleted,
                    diff,
                },
                del_sigs,
                Vec::new(),
            )
        }
        (None, None) => (
            RepoFileEntry {
                relative_path: item.rel_path,
                change: FileChangeKind::Modified,
                diff: None,
            },
            Vec::new(),
            Vec::new(),
        ),
    }
}

fn collect_all_decls(tree: &SyntaxTree, file: &str, out: &mut Vec<DeclSignature>) {
    for i in 0..tree.nodes.len() {
        let nid = NodeId(i as u32);
        let n = tree.node(nid);
        if n.flags.contains(NodeFlags::IS_DECL)
            && n.subtree_size >= 8
            && let Some(name) = tree.declaration_name(nid)
        {
            out.push(DeclSignature {
                file: file.to_string(),
                kind: tree.kind_str(nid).to_string(),
                name: name.to_string(),
                exact_hash: n.exact_hash,
                alpha_hash: n.alpha_hash,
                subtree_size: n.subtree_size,
                lines: tree.lines.line_span(n.span),
            });
        }
    }
}

fn collect_decl_in_span(
    tree: &SyntaxTree,
    file: &str,
    span: treediff_core::Span,
    out: &mut Vec<DeclSignature>,
) {
    for i in 0..tree.nodes.len() {
        let nid = NodeId(i as u32);
        let n = tree.node(nid);
        if n.span.start >= span.start
            && n.span.end <= span.end
            && n.flags.contains(NodeFlags::IS_DECL)
            && n.subtree_size >= 8
            && let Some(name) = tree.declaration_name(nid)
        {
            out.push(DeclSignature {
                file: file.to_string(),
                kind: tree.kind_str(nid).to_string(),
                name: name.to_string(),
                exact_hash: n.exact_hash,
                alpha_hash: n.alpha_hash,
                subtree_size: n.subtree_size,
                lines: tree.lines.line_span(n.span),
            });
        }
    }
}

fn find_cross_file_moves(deleted: &[DeclSignature], added: &[DeclSignature]) -> Vec<CrossFileMove> {
    let mut moves = Vec::new();
    let mut used_added = vec![false; added.len()];
    let mut used_deleted = vec![false; deleted.len()];

    // Pass 1: exact_hash cross-file matches
    let mut add_by_exact: HashMap<u64, Vec<usize>> = HashMap::new();
    for (j, a) in added.iter().enumerate() {
        add_by_exact.entry(a.exact_hash).or_default().push(j);
    }

    for (i, d) in deleted.iter().enumerate() {
        if let Some(cands) = add_by_exact.get(&d.exact_hash) {
            for &j in cands {
                if !used_added[j] && added[j].file != d.file && added[j].kind == d.kind {
                    used_deleted[i] = true;
                    used_added[j] = true;
                    moves.push(CrossFileMove {
                        from_file: d.file.clone(),
                        to_file: added[j].file.clone(),
                        node_kind: d.kind.clone(),
                        name: d.name.clone(),
                        renamed_to: (d.name != added[j].name).then(|| added[j].name.clone()),
                        left_lines: d.lines,
                        right_lines: added[j].lines,
                        confidence: 1.0,
                    });
                    break;
                }
            }
        }
    }

    // Pass 2: alpha_hash cross-file matches (moved + renamed across files!)
    let mut add_by_alpha: HashMap<u64, Vec<usize>> = HashMap::new();
    for (j, a) in added.iter().enumerate() {
        if !used_added[j] {
            add_by_alpha.entry(a.alpha_hash).or_default().push(j);
        }
    }

    for (i, d) in deleted.iter().enumerate() {
        if used_deleted[i] {
            continue;
        }
        if let Some(cands) = add_by_alpha.get(&d.alpha_hash) {
            for &j in cands {
                if !used_added[j]
                    && added[j].file != d.file
                    && added[j].kind == d.kind
                    && added[j].subtree_size == d.subtree_size
                {
                    used_deleted[i] = true;
                    used_added[j] = true;
                    moves.push(CrossFileMove {
                        from_file: d.file.clone(),
                        to_file: added[j].file.clone(),
                        node_kind: d.kind.clone(),
                        name: d.name.clone(),
                        renamed_to: (d.name != added[j].name).then(|| added[j].name.clone()),
                        left_lines: d.lines,
                        right_lines: added[j].lines,
                        confidence: 0.90,
                    });
                    break;
                }
            }
        }
    }

    moves
}

fn collect_files(root: &Path) -> Result<BTreeMap<String, PathBuf>, RepoError> {
    let mut map = BTreeMap::new();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .follow_links(false)
        .build();
    for entry in walker.flatten() {
        if entry.file_type().is_some_and(|ft| ft.is_file()) {
            let p = entry.path();
            if p.components().any(|c| c.as_os_str() == ".git") {
                continue;
            }
            if let Ok(rel) = p.strip_prefix(root) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                map.insert(rel_str, p.to_path_buf());
            }
        }
    }
    Ok(map)
}

fn is_binary(bytes: &[u8]) -> bool {
    let check = &bytes[..bytes.len().min(8192)];
    check.contains(&0)
}

fn is_zero_oid(oid: &str) -> bool {
    oid.bytes().all(|b| b == b'0')
}

fn git_cat_blob(repo_root: &Path, oid: &str) -> Result<Vec<u8>, RepoError> {
    let out = Command::new("git")
        .current_dir(repo_root)
        .args(["cat-file", "-p", oid])
        .output()?;
    if !out.status.success() {
        return Err(RepoError::Git(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(out.stdout)
}

fn parse_git_raw_z(raw: &[u8]) -> Vec<(char, String, String, String)> {
    let mut out = Vec::new();
    let parts: Vec<&[u8]> = raw.split(|&b| b == 0).collect();
    let mut i = 0;
    while i + 1 < parts.len() {
        let meta = String::from_utf8_lossy(parts[i]);
        if let Some(rest) = meta.strip_prefix(':') {
            let fields: Vec<&str> = rest.split_whitespace().collect();
            if fields.len() >= 5 {
                let old_oid = fields[2].to_string();
                let new_oid = fields[3].to_string();
                let status = fields[4].chars().next().unwrap_or('M');
                let path = String::from_utf8_lossy(parts[i + 1]).to_string();
                out.push((status, old_oid, new_oid, path));
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}
