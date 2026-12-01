use treediff_core::{
    NodeFlags, Span, StringInterner, SyntaxTree, TextEdit, apply_text_edits, verify_reconstruction,
};

#[test]
fn interner_deduplicates_and_handles_empty() {
    let mut interner = StringInterner::new();
    let empty = interner.intern("");
    assert_eq!(interner.resolve(empty), "");
    let a1 = interner.intern("function_item");
    let b = interner.intern("identifier");
    let a2 = interner.intern("function_item");
    assert_eq!(a1, a2);
    assert_ne!(a1, b);
    assert_eq!(interner.resolve(a1), "function_item");

    // Stress rehash with 1000 unique symbols
    let ids: Vec<_> = (0..1000)
        .map(|i| interner.intern(&format!("sym_{i}")))
        .collect();
    for (i, id) in ids.iter().enumerate() {
        assert_eq!(interner.resolve(*id), format!("sym_{i}"));
    }
}

#[test]
fn alpha_hash_invariant_under_identifier_rename() {
    let mut t1 = SyntaxTree::new("rust", "fn foo(x: i32) -> i32 { x + 1 }".into());
    let r1 = t1.alloc_node(
        "function_item",
        "",
        "",
        Span::new(0, 31),
        NodeFlags::IS_NAMED,
    );
    t1.root = r1;
    let id1 = t1.alloc_node(
        "identifier",
        "name",
        "foo",
        Span::new(3, 6),
        NodeFlags::IS_NAMED
            .union(NodeFlags::IS_LEAF)
            .union(NodeFlags::IS_IDENT),
    );
    let p1 = t1.alloc_node(
        "identifier",
        "param",
        "x",
        Span::new(7, 8),
        NodeFlags::IS_NAMED
            .union(NodeFlags::IS_LEAF)
            .union(NodeFlags::IS_IDENT),
    );
    let lit1 = t1.alloc_node(
        "integer_literal",
        "",
        "1",
        Span::new(28, 29),
        NodeFlags::IS_NAMED
            .union(NodeFlags::IS_LEAF)
            .union(NodeFlags::IS_LITERAL),
    );
    t1.append_child(r1, id1);
    t1.append_child(r1, p1);
    t1.append_child(r1, lit1);
    t1.finalize_hashes();

    let mut t2 = SyntaxTree::new("rust", "fn bar(y: i32) -> i32 { y + 2 }".into());
    let r2 = t2.alloc_node(
        "function_item",
        "",
        "",
        Span::new(0, 31),
        NodeFlags::IS_NAMED,
    );
    t2.root = r2;
    let id2 = t2.alloc_node(
        "identifier",
        "name",
        "bar",
        Span::new(3, 6),
        NodeFlags::IS_NAMED
            .union(NodeFlags::IS_LEAF)
            .union(NodeFlags::IS_IDENT),
    );
    let p2 = t2.alloc_node(
        "identifier",
        "param",
        "y",
        Span::new(7, 8),
        NodeFlags::IS_NAMED
            .union(NodeFlags::IS_LEAF)
            .union(NodeFlags::IS_IDENT),
    );
    let lit2 = t2.alloc_node(
        "integer_literal",
        "",
        "2",
        Span::new(28, 29),
        NodeFlags::IS_NAMED
            .union(NodeFlags::IS_LEAF)
            .union(NodeFlags::IS_LITERAL),
    );
    t2.append_child(r2, id2);
    t2.append_child(r2, p2);
    t2.append_child(r2, lit2);
    t2.finalize_hashes();

    assert_ne!(t1.node(r1).exact_hash, t2.node(r2).exact_hash);
    assert_eq!(t1.node(r1).alpha_hash, t2.node(r2).alpha_hash);
    assert_eq!(
        SyntaxTree::sketch_similarity(t1.node(r1).sim_sketch, t2.node(r2).sim_sketch),
        1.0
    );
}

#[test]
fn deep_tree_does_not_overflow_stack() {
    let depth = 2500;
    let mut tree = SyntaxTree::new("test", "a".into());
    let root = tree.alloc_node("root", "", "", Span::new(0, 1), NodeFlags::IS_NAMED);
    tree.root = root;
    let mut cur = root;
    for _ in 0..depth {
        let next = tree.alloc_node("block", "", "", Span::new(0, 1), NodeFlags::IS_NAMED);
        tree.append_child(cur, next);
        cur = next;
    }
    tree.finalize_hashes();
    assert_eq!(tree.node(root).height as usize, depth + 1);
    assert_eq!(tree.node(root).subtree_size as usize, depth + 1);
}

#[test]
fn reconstruction_handles_utf8_and_detects_errors() {
    let old = "fn greet() { println!(\"hello 🌍\"); }\n";
    let new = "fn greet_world() { println!(\"hola 🚀!\"); }\n";
    let start_msg = old.find("hello 🌍").unwrap() as u32;
    let end_msg = start_msg + "hello 🌍".len() as u32;
    let edits = vec![
        TextEdit {
            start: 3,
            end: 8,
            replacement: "greet_world".into(),
        },
        TextEdit {
            start: start_msg,
            end: end_msg,
            replacement: "hola 🚀!".into(),
        },
    ];
    let res = apply_text_edits(old, &edits).unwrap();
    assert_eq!(res, new);
    assert!(verify_reconstruction(old, new, &edits).is_ok());

    // Mid-UTF-8 byte offset must return Err rather than panicking
    let mid_utf8 = vec![TextEdit {
        start: start_msg + 7,
        end: end_msg,
        replacement: "x".into(),
    }];
    assert!(apply_text_edits(old, &mid_utf8).is_err());

    // Overlapping edit must error
    let bad = vec![
        TextEdit {
            start: 0,
            end: 5,
            replacement: "a".into(),
        },
        TextEdit {
            start: 4,
            end: 6,
            replacement: "b".into(),
        },
    ];
    assert!(apply_text_edits(old, &bad).is_err());
}
