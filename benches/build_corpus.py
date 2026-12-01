r"""
Builds reproducible ground-truth, scaling, and malformed benchmark corpora
in D:\treediff\benches\corpus\ (plus extracts real Git commit pairs if repos are present).
"""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

CORPUS_DIR = Path(__file__).resolve().parent / "corpus"


def write_pair(category: str, name: str, ext: str, left: str, right: str, meta: dict) -> None:
    d = CORPUS_DIR / category / name
    d.mkdir(parents=True, exist_ok=True)
    (d / f"left.{ext}").write_text(left, encoding="utf-8")
    (d / f"right.{ext}").write_text(right, encoding="utf-8")
    meta["ext"] = ext
    meta["category"] = category
    meta["name"] = name
    (d / "meta.json").write_text(json.dumps(meta, indent=2), encoding="utf-8")


def build_ground_truth() -> None:
    # 1. Function Move & Reorder (Rust)
    write_pair(
        "ground_truth",
        "01_rust_move_reorder",
        "rs",
        """pub fn parse_header(buf: &[u8]) -> Option<u32> {
    if buf.len() < 4 {
        return None;
    }
    let val = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    Some(val ^ 0xA5A5)
}

pub fn checksum(data: &[u8]) -> u32 {
    let mut acc: u32 = 0;
    for &b in data {
        acc = acc.wrapping_add(b as u32);
    }
    acc
}

pub fn validate(data: &[u8]) -> bool {
    parse_header(data).is_some() && checksum(data) > 0
}
""",
        """pub fn checksum(data: &[u8]) -> u32 {
    let mut acc: u32 = 0;
    for &b in data {
        acc = acc.wrapping_add(b as u32);
    }
    acc
}

pub fn validate(data: &[u8]) -> bool {
    parse_header(data).is_some() && checksum(data) > 0
}

pub fn parse_header(buf: &[u8]) -> Option<u32> {
    if buf.len() < 4 {
        return None;
    }
    let val = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    Some(val ^ 0xA5A5)
}
""",
        {"expected_moves": ["parse_header"], "expected_renames": []},
    )

    # 2. Symbol & Function Rename (Python)
    write_pair(
        "ground_truth",
        "02_python_rename_refactor",
        "py",
        """def compute_discount(cart_items, promo_rate):
    subtotal = 0.0
    for item in cart_items:
        subtotal += item.price * item.qty
    discount = subtotal * promo_rate
    return max(0.0, subtotal - discount)
""",
        """def calculate_rebate(order_lines, coupon_ratio):
    gross_amount = 0.0
    for line in order_lines:
        gross_amount += line.price * line.qty
    rebate = gross_amount * coupon_ratio
    return max(0.0, gross_amount - rebate)
""",
        {
            "expected_moves": [],
            "expected_renames": [
                ["compute_discount", "calculate_rebate"],
                ["subtotal", "gross_amount"],
                ["promo_rate", "coupon_ratio"],
            ],
        },
    )

    # 3. Duplicate Code Disambiguation (Go)
    write_pair(
        "ground_truth",
        "03_go_duplicate_disambig",
        "go",
        """package auth

func CheckAdmin(role string) bool {
    if role == "" {
        return false
    }
    return role == "admin"
}

func CheckEditor(role string) bool {
    if role == "" {
        return false
    }
    return role == "editor"
}
""",
        """package auth

func CheckAdmin(role string) bool {
    if role == "" {
        return false
    }
    return role == "superadmin"
}

func CheckEditor(role string) bool {
    if role == "" {
        return false
    }
    return role == "editor"
}
""",
        {"expected_moves": [], "expected_renames": [], "changed_fn": "CheckAdmin"},
    )

    # 4. TypeScript Nested Class + Method Move & Edit
    write_pair(
        "ground_truth",
        "04_ts_method_move_edit",
        "ts",
        """export class Scheduler {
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
""",
        """export class Scheduler {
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
""",
        {"expected_moves": ["enqueue"], "expected_renames": []},
    )

    # 5. Malformed Syntax Resilience (Rust + Python)
    write_pair(
        "malformed",
        "05_rust_syntax_error",
        "rs",
        """fn intact_one(x: i32) -> i32 {
    x * 3 + 1
}

fn broken_mid(a: i32, {
    let v = a + ??? ;
    if v > { return
}

fn intact_two(y: i32) -> i32 {
    y - 7
}
""",
        """fn intact_one(x: i32) -> i32 {
    x * 3 + 2
}

fn broken_mid(a: i32, {
    let v = a + ??? ;
    if v > { return
}

fn intact_two(y: i32) -> i32 {
    y - 7
}
""",
        {"malformed": True},
    )


def build_scaling() -> None:
    sizes = [100, 500, 1500, 5000, 12000]
    for n in sizes:
        left_lines = []
        right_lines = []
        for i in range(n):
            left_lines.append(f"pub fn compute_{i}(x: i64) -> i64 {{ x.wrapping_mul({i + 1}) + {i} }}")
            if i == n // 3:
                right_lines.append(
                    f"pub fn compute_{i}(x: i64) -> i64 {{ x.wrapping_mul({i + 99}) + {i} }}"
                )
            elif i == (2 * n) // 3:
                # Renamed parameter
                right_lines.append(
                    f"pub fn compute_{i}(val: i64) -> i64 {{ val.wrapping_mul({i + 1}) + {i} }}"
                )
            else:
                right_lines.append(f"pub fn compute_{i}(x: i64) -> i64 {{ x.wrapping_mul({i + 1}) + {i} }}")

        # Also move function 0 to the end in right!
        moved = right_lines.pop(0)
        right_lines.append(moved)

        write_pair(
            "scaling",
            f"rust_{n}_fns",
            "rs",
            "\n".join(left_lines) + "\n",
            "\n".join(right_lines) + "\n",
            {"lines": n},
        )


def extract_git_commits(repo_url: str, local_name: str, max_pairs: int = 4) -> None:
    repos_root = Path(r"D:\treediff-bench\repos")
    repos_root.mkdir(parents=True, exist_ok=True)
    repo_dir = repos_root / local_name
    if not repo_dir.exists():
        print(f"Cloning shallow repo {repo_url} -> {repo_dir} ...")
        subprocess.run(
            ["git", "clone", "--depth", "25", repo_url, str(repo_dir)],
            check=True,
        )

    log_out = subprocess.check_output(
        ["git", "-C", str(repo_dir), "log", "-n", "20", "--pretty=format:%H"],
        text=True,
    ).splitlines()

    count = 0
    for i in range(len(log_out) - 1):
        if count >= max_pairs:
            break
        new_sha, old_sha = log_out[i], log_out[i + 1]
        diff_files = subprocess.check_output(
            ["git", "-C", str(repo_dir), "diff", "--name-only", old_sha, new_sha],
            text=True,
        ).splitlines()
        for f in diff_files:
            ext = Path(f).suffix.lstrip(".")
            if ext in ("rs", "py", "ts", "js", "go", "c"):
                try:
                    left = subprocess.check_output(
                        ["git", "-C", str(repo_dir), "show", f"{old_sha}:{f}"],
                        text=True,
                        errors="replace",
                    )
                    right = subprocess.check_output(
                        ["git", "-C", str(repo_dir), "show", f"{new_sha}:{f}"],
                        text=True,
                        errors="replace",
                    )
                    if 200 <= len(left) <= 150_000 and left != right:
                        safe = f.replace("/", "_").replace(".", "_")
                        write_pair(
                            "real_repos",
                            f"{local_name}_{i}_{safe}",
                            ext,
                            left,
                            right,
                            {"repo": repo_url, "commit": new_sha, "file": f},
                        )
                        count += 1
                        break
                except subprocess.CalledProcessError:
                    continue


if __name__ == "__main__":
    build_ground_truth()
    build_scaling()
    # Extract real commits from Wilfred/difftastic & BurntSushi/ripgrep (fast shallow clones)
    for url, name in [
        ("https://github.com/BurntSushi/ripgrep.git", "ripgrep"),
        ("https://github.com/psf/requests.git", "requests"),
    ]:
        try:
            extract_git_commits(url, name, max_pairs=4)
        except Exception as e:
            print(f"Warning: skipping real repo {name}: {e}")
    print(f"Corpus generated at {CORPUS_DIR}")
