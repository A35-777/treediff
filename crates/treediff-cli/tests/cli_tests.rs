use std::fs;
use std::process::Command;

#[test]
fn cli_supports_languages_json_exit_codes_and_git_external_diff() {
    let bin = env!("CARGO_BIN_EXE_treediff");

    // --languages
    let out = Command::new(bin).arg("--languages").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("rust"));
    assert!(stdout.contains("python"));
    assert!(stdout.contains("structural-fallback"));

    let dir = std::env::temp_dir().join(format!("treediff_cli_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let left = dir.join("a.rs");
    let right = dir.join("b.rs");
    fs::write(&left, "fn main() { let x = 1; }\n").unwrap();
    fs::write(&right, "fn main() { let x = 2; }\n").unwrap();

    // --exit-code returns 1 when different, 0 when identical
    let diff_exit = Command::new(bin)
        .args([
            left.to_str().unwrap(),
            right.to_str().unwrap(),
            "--exit-code",
            "--verify",
            "--format",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(diff_exit.status.code(), Some(1));
    let json_text = String::from_utf8_lossy(&diff_exit.stdout);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed["schema_version"], "1.0");
    assert_eq!(parsed["stats"]["reconstruction_verified"], true);

    let same_exit = Command::new(bin)
        .args([
            left.to_str().unwrap(),
            left.to_str().unwrap(),
            "--exit-code",
        ])
        .output()
        .unwrap();
    assert_eq!(same_exit.status.code(), Some(0));

    // Git 7-arg external diff protocol:
    // path old-file old-hex old-mode new-file new-hex new-mode
    let ext_out = Command::new(bin)
        .args([
            "src/main.rs",
            left.to_str().unwrap(),
            "0000000",
            "100644",
            right.to_str().unwrap(),
            "1111111",
            "100644",
        ])
        .output()
        .unwrap();
    assert_eq!(ext_out.status.code(), Some(0));
    let ext_stdout = String::from_utf8_lossy(&ext_out.stdout);
    assert!(ext_stdout.contains("a/src/main.rs"));

    let _ = fs::remove_dir_all(&dir);
}
