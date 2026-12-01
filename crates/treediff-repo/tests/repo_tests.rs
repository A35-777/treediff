use std::fs;
use std::process::Command;
use treediff_repo::{RepoDiffOptions, diff_directories, diff_git_revisions};

#[test]
fn detects_cross_file_function_move_in_directory_diff() {
    let base = std::env::temp_dir().join(format!("treediff_repo_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let left_dir = base.join("left");
    let right_dir = base.join("right");
    fs::create_dir_all(&left_dir).unwrap();
    fs::create_dir_all(&right_dir).unwrap();

    fs::write(
        left_dir.join("math.rs"),
        "pub fn helper_calc(a: i32, b: i32) -> i32 {\n    let s = a + b;\n    s * 2\n}\n\npub fn keep_me() -> i32 { 1 }\n",
    )
    .unwrap();
    fs::write(left_dir.join("utils.rs"), "pub fn existing() {}\n").unwrap();

    fs::write(right_dir.join("math.rs"), "pub fn keep_me() -> i32 { 1 }\n").unwrap();
    fs::write(
        right_dir.join("utils.rs"),
        "pub fn existing() {}\n\npub fn helper_calc_v2(x: i32, y: i32) -> i32 {\n    let sum = x + y;\n    sum * 2\n}\n",
    )
    .unwrap();

    let opts = RepoDiffOptions {
        detect_cross_file_moves: true,
        ..Default::default()
    };
    let res = diff_directories(&left_dir, &right_dir, &opts).unwrap();
    assert_eq!(res.total_files_changed, 2);
    assert!(
        !res.cross_file_moves.is_empty(),
        "expected cross-file move detection from math.rs -> utils.rs"
    );
    let m = &res.cross_file_moves[0];
    assert_eq!(m.from_file, "math.rs");
    assert_eq!(m.to_file, "utils.rs");
    assert_eq!(m.name, "helper_calc");
    assert_eq!(m.renamed_to.as_deref(), Some("helper_calc_v2"));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn diffs_real_git_commits() {
    let repo = std::env::temp_dir().join(format!("treediff_git_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&repo);
    fs::create_dir_all(&repo).unwrap();

    let run_git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };

    run_git(&["init"]);
    run_git(&["config", "user.name", "Treediff Test"]);
    run_git(&["config", "user.email", "test@treediff.dev"]);

    fs::write(
        repo.join("app.py"),
        "def greet(name):\n    return f'hello {name}'\n",
    )
    .unwrap();
    run_git(&["add", "."]);
    run_git(&["commit", "-m", "init"]);

    fs::write(
        repo.join("app.py"),
        "def greet_user(user_name):\n    return f'hello {user_name}'\n",
    )
    .unwrap();
    run_git(&["add", "."]);
    run_git(&["commit", "-m", "rename"]);

    let opts = RepoDiffOptions {
        detect_cross_file_moves: true,
        ..Default::default()
    };
    let res = diff_git_revisions(&repo, "HEAD~1", Some("HEAD"), &opts).unwrap();
    assert_eq!(res.total_files_changed, 1);
    assert_eq!(res.files[0].relative_path, "app.py");

    let _ = fs::remove_dir_all(&repo);
}
