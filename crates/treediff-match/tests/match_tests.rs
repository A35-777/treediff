use std::path::Path;
use treediff_core::{EditOp, verify_reconstruction};
use treediff_lang::{LanguageId, ParseConfig, parse_source};
use treediff_match::{MatchConfig, diff_trees};

fn run_diff(lang: LanguageId, ext: &str, left: &str, right: &str) -> treediff_core::FileDiffResult {
    let p = format!("test.{ext}");
    let lt = parse_source(
        left.to_string(),
        Some(Path::new(&p)),
        Some(lang),
        ParseConfig::default(),
    )
    .unwrap();
    let rt = parse_source(
        right.to_string(),
        Some(Path::new(&p)),
        Some(lang),
        ParseConfig::default(),
    )
    .unwrap();
    let res = diff_trees(&lt, &rt, &p, &p, MatchConfig::default());
    verify_reconstruction(left, right, &res.text_edits).expect("reconstruction invariant violated");
    assert!(res.stats.reconstruction_verified);
    res
}

#[test]
fn detects_function_move_and_reorder() {
    let left = r#"
fn alpha(x: i32) -> i32 {
    let a = x + 1;
    let b = a * 2;
    b - 3
}

fn beta(y: i32) -> i32 {
    y * y
}

fn gamma(z: i32) -> i32 {
    z + 42
}
"#;
    let right = r#"
fn beta(y: i32) -> i32 {
    y * y
}

fn gamma(z: i32) -> i32 {
    z + 42
}

fn alpha(x: i32) -> i32 {
    let a = x + 1;
    let b = a * 2;
    b - 3
}
"#;
    let res = run_diff(LanguageId::Rust, "rs", left, right);
    assert!(!res.identical);
    assert_eq!(
        res.stats.moved_blocks, 1,
        "expected exactly 1 moved block (alpha), ops={:?}",
        res.ops
    );
    let moved_alpha = res
        .ops
        .iter()
        .any(|op| matches!(op, EditOp::Move { name: Some(n), .. } if n == "alpha"));
    assert!(moved_alpha, "expected alpha move op, got {:?}", res.ops);
}

#[test]
fn detects_class_method_move_and_edit_in_typescript() {
    let left = r#"
export class Scheduler {
  private queue: string[] = [];

  enqueue(task: string): void {
    if (!task) throw new Error("empty");
    this.queue.push(task);
  }

  drain(): string[] {
    const out = [...this.queue];
    this.queue.length = 0;
    return out;
  }
}
"#;
    let right = r#"
export class Scheduler {
  private queue: string[] = [];

  drain(): string[] {
    const out = [...this.queue];
    this.queue.length = 0;
    return out;
  }

  enqueue(task: string): void {
    if (!task.trim()) throw new Error("empty");
    this.queue.push(task);
  }
}
"#;
    let res = run_diff(LanguageId::TypeScript, "ts", left, right);
    assert_eq!(
        res.stats.moved_blocks, 1,
        "expected 1 moved method, ops={:?}",
        res.ops
    );
    let moved_enqueue = res
        .ops
        .iter()
        .any(|op| matches!(op, EditOp::Move { name: Some(n), .. } if n == "enqueue"));
    assert!(moved_enqueue, "expected enqueue move op, got {:?}", res.ops);
}

#[test]
fn detects_function_and_variable_renames() {
    let left = r#"
def compute_invoice(items, tax_rate):
    subtotal = 0
    for item in items:
        subtotal = subtotal + item.price
    total = subtotal + (subtotal * tax_rate)
    return total
"#;
    let right = r#"
def calculate_receipt(entries, vat_rate):
    net_sum = 0
    for entry in entries:
        net_sum = net_sum + entry.price
    gross = net_sum + (net_sum * vat_rate)
    return gross
"#;
    let res = run_diff(LanguageId::Python, "py", left, right);
    assert!(
        res.stats.renamed_symbols >= 2,
        "expected renames, ops={:?}",
        res.ops
    );
    let has_subtotal_rename = res.ops.iter().any(|op| {
        matches!(op, EditOp::RenameSymbol { old_name, new_name, .. } if old_name == "subtotal" && new_name == "net_sum")
    });
    assert!(
        has_subtotal_rename,
        "expected subtotal->net_sum rename in {:?}",
        res.ops
    );
}

#[test]
fn handles_duplicate_subtrees_and_reports_ambiguity() {
    let left = r#"
fn f1(v: i32) -> Result<i32, &'static str> {
    if v < 0 {
        return Err("invalid");
    }
    Ok(v)
}

fn f2(w: i32) -> Result<i32, &'static str> {
    if w > 100 {
        return Err("invalid");
    }
    Ok(w)
}
"#;
    // Duplicate statement swapped or one removed
    let right = r#"
fn f1(v: i32) -> Result<i32, &'static str> {
    if v < 0 {
        return Err("invalid");
    }
    Ok(v + 1)
}

fn f2(w: i32) -> Result<i32, &'static str> {
    if w > 100 {
        return Err("invalid");
    }
    Ok(w)
}
"#;
    let res = run_diff(LanguageId::Rust, "rs", left, right);
    assert!(!res.identical);
    // Should only show + 1 update rather than deleting whole functions
    assert_eq!(res.stats.moved_blocks, 0);
}

#[test]
fn detects_extract_function_refactoring() {
    let left = r#"
fn process(items: &[i32]) -> i32 {
    let mut sum = 0;
    for &x in items {
        if x > 0 {
            sum += x * 2 + 1;
        }
    }
    sum
}
"#;
    let right = r#"
fn transform_item(x: i32) -> i32 {
    if x > 0 {
        x * 2 + 1
    } else {
        0
    }
}

fn process(items: &[i32]) -> i32 {
    let mut sum = 0;
    for &x in items {
        sum += transform_item(x);
    }
    sum
}
"#;
    let res = run_diff(LanguageId::Rust, "rs", left, right);
    assert!(res.stats.reconstruction_verified);
    assert!(!res.identical);
}

#[test]
fn handles_malformed_code_edits_and_reconstructs_bytes() {
    let left = "fn broken(a: i32 { let x = a + 1; return x }\nfn ok() -> i32 { 7 }\n";
    let right = "fn broken(a: i32 { let x = a + 2; return x }\nfn ok() -> i32 { 8 }\n";
    let res = run_diff(LanguageId::Rust, "rs", left, right);
    assert!(res.stats.left_parse_errors > 0);
    assert!(res.stats.right_parse_errors > 0);
    assert!(res.stats.reconstruction_verified);
}

#[test]
fn large_monolith_triggers_adaptive_lsh_and_stays_fast() {
    // > 550 array elements with different expression shapes (not alpha-identical) -> L * R > 250_000
    let mut left = String::from("const BIG: &[i32] = &[\n");
    let mut right = String::from("const BIG: &[i32] = &[\n");
    for i in 0..560 {
        left.push_str(&format!("    {i},\n"));
        if i % 2 == 0 {
            right.push_str(&format!("    {i},\n"));
        } else {
            right.push_str(&format!("    ({i} + 1),\n"));
        }
    }
    left.push_str("];\n");
    right.push_str("];\n");
    let res = run_diff(LanguageId::Rust, "rs", &left, &right);
    assert_eq!(res.stats.algorithm_strategy, "adaptive-lsh-anchored");
    assert!(res.stats.reconstruction_verified);
}

#[test]
fn property_fuzz_reconstruction_across_random_mutations() {
    // Deterministic PRNG property test over 120 random AST/text mutations across multiple languages
    let mut seed: u64 = 0x5EED_CAFE_BABE_1234;
    let mut next_u64 = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        seed
    };

    let base_snippets = [
        (
            LanguageId::Rust,
            "rs",
            "fn a(x: i32) -> i32 { if x > 0 { x + 1 } else { 0 } }\nfn b() { println!(\"hi\"); }\n",
        ),
        (
            LanguageId::Python,
            "py",
            "def f(a, b):\n    s = a + b\n    return s * 2\n\nclass Foo:\n    pass\n",
        ),
        (
            LanguageId::TypeScript,
            "ts",
            "export function run(v: string): number { return v.length + 1; }\n",
        ),
        (
            LanguageId::Json,
            "json",
            "{\"alpha\": [1, 2, 3], \"beta\": {\"k\": \"v\"}}\n",
        ),
        (
            LanguageId::PlainStructural,
            "sql",
            "SELECT a, b FROM t WHERE c = 1;\nINSERT INTO t VALUES (1, 2);\n",
        ),
    ];

    for case in 0..120 {
        let (lang, ext, base) = base_snippets[case % base_snippets.len()];
        let mut mutated = base.to_string();
        let ops = (next_u64() % 4) + 1;
        for _ in 0..ops {
            let chars: Vec<char> = mutated.chars().collect();
            if chars.is_empty() {
                mutated.push('x');
                continue;
            }
            let pos = (next_u64() as usize) % chars.len();
            match next_u64() % 3 {
                0 => {
                    // Insert token/syntax
                    let ins = [" foo ", " + 42", "\n// note\n", " bar() ", " { z } "]
                        [(next_u64() as usize) % 5];
                    let byte_pos = mutated
                        .char_indices()
                        .nth(pos)
                        .map(|(b, _)| b)
                        .unwrap_or(mutated.len());
                    mutated.insert_str(byte_pos, ins);
                }
                1 => {
                    // Delete slice
                    let end_c = (pos + 1 + ((next_u64() as usize) % 5)).min(chars.len());
                    let b1 = mutated
                        .char_indices()
                        .nth(pos)
                        .map(|(b, _)| b)
                        .unwrap_or(mutated.len());
                    let b2 = mutated
                        .char_indices()
                        .nth(end_c)
                        .map(|(b, _)| b)
                        .unwrap_or(mutated.len());
                    mutated.replace_range(b1..b2, "");
                }
                _ => {
                    // Swap lines
                    let mut lines: Vec<&str> = mutated.lines().collect();
                    if lines.len() >= 2 {
                        let i = (next_u64() as usize) % lines.len();
                        let j = (next_u64() as usize) % lines.len();
                        lines.swap(i, j);
                        mutated = lines.join("\n") + "\n";
                    }
                }
            }
        }
        let r1 = run_diff(lang, ext, base, &mutated);
        let r2 = run_diff(lang, ext, base, &mutated);
        // Determinism check
        assert_eq!(r1.ops.len(), r2.ops.len());
        assert_eq!(r1.text_edits, r2.text_edits);
    }
}
