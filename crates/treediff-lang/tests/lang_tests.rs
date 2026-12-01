use std::path::Path;
use treediff_lang::{LanguageId, ParseConfig, parse_source};

#[test]
fn parses_all_supported_languages_and_fallback() {
    let samples: &[(&str, &str)] = &[
        ("a.rs", "pub fn add(a: i32, b: i32) -> i32 { a + b }"),
        ("a.py", "def add(a, b):\n    return a + b\n"),
        ("a.js", "function add(a, b) { return a + b; }"),
        (
            "a.ts",
            "export function add(a: number, b: number): number { return a + b; }",
        ),
        ("a.tsx", "export const App = () => <div>Hello</div>;"),
        (
            "a.go",
            "package main\nfunc add(a int, b int) int { return a + b }\n",
        ),
        ("a.c", "int add(int a, int b) { return a + b; }"),
        (
            "a.cpp",
            "namespace m { int add(int a, int b) { return a + b; } }",
        ),
        (
            "a.java",
            "class A { int add(int a, int b) { return a + b; } }",
        ),
        ("a.json", "{\"a\": 1, \"b\": [true, false]}"),
        ("a.toml", "[package]\nname = \"treediff\"\n"),
        ("a.yaml", "name: treediff\nitems:\n  - one\n"),
        ("a.html", "<html><body><h1>Hi</h1></body></html>"),
        ("a.css", "body { color: #fff; margin: 0; }"),
        ("a.sh", "#!/bin/bash\necho \"hello\"\n"),
        ("a.rb", "def add(a, b)\n  a + b\nend\n"),
        ("a.zig", "pub fn add(a: i32, b: i32) i32 { return a + b; }"),
        ("a.sql", "SELECT id, name FROM users WHERE active = 1;"),
    ];

    for (fname, src) in samples {
        let tree = parse_source(
            (*src).to_string(),
            Some(Path::new(fname)),
            None,
            ParseConfig::default(),
        )
        .unwrap_or_else(|e| panic!("failed to parse {fname}: {e}"));
        assert!(tree.nodes.len() >= 3, "too few nodes for {fname}");
        assert_ne!(tree.node(tree.root).exact_hash, 0);
        if *fname == "a.sql" {
            assert!(tree.used_fallback_parser);
        } else {
            assert!(
                !tree.used_fallback_parser,
                "{fname} unexpectedly used fallback"
            );
        }
    }
}

#[test]
fn recovers_from_malformed_syntax_without_crashing() {
    let broken_rust = r#"
        fn healthy_before(x: i32) -> i32 { x * 2 }
        fn broken_mid(a: i32) {
            let y = a + ??? ;
            if y > { return }
        }
        fn healthy_after(z: i32) -> i32 { z + 10 }
    "#;
    let tree = parse_source(
        broken_rust.to_string(),
        Some(Path::new("broken.rs")),
        None,
        ParseConfig::default(),
    )
    .unwrap();
    assert!(tree.error_count + tree.missing_count > 0);
    // Healthy declarations remain discoverable
    let has_before = tree.nodes.iter().any(|n| {
        tree.interner.resolve(n.kind) == "function_item"
            && n.span.slice(&tree.source).contains("healthy_before")
    });
    let has_after = tree.nodes.iter().any(|n| {
        tree.interner.resolve(n.kind) == "function_item"
            && n.span.slice(&tree.source).contains("healthy_after")
    });
    assert!(has_before && has_after);
}

#[test]
fn adversarial_deep_nesting_and_size_limit() {
    let depth = 3000;
    let mut deep = String::with_capacity(depth * 2 + 10);
    for _ in 0..depth {
        deep.push('(');
    }
    deep.push('1');
    for _ in 0..depth {
        deep.push(')');
    }
    let tree = parse_source(
        deep,
        Some(Path::new("deep.rs")),
        Some(LanguageId::Rust),
        ParseConfig {
            max_depth: 512,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(tree.node(tree.root).height <= 513);

    // Max bytes safety check
    let res = parse_source(
        "fn a() {}".to_string(),
        Some(Path::new("a.rs")),
        None,
        ParseConfig {
            max_bytes: 4,
            ..Default::default()
        },
    );
    assert!(res.is_err());
}
