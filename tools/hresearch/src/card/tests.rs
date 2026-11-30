//! The card shapes' checks and rendering, against sources held in memory.

use super::*;
use serde_json::json;

fn sources() -> BTreeMap<i64, String> {
    BTreeMap::from([
        (
            1,
            "https://docs.rs/bevy/0.19.1/bevy/struct.App.html".to_string(),
        ),
        (
            2,
            "https://github.com/o/r/blob/v1.0.0/src/lib.rs".to_string(),
        ),
    ])
}

const SOURCE_TWO: &str =
    "fn other() {}\nfn main() {\n    App::new().run();\n}\n// it may panic if run twice\n";

fn text(id: i64) -> Result<String, String> {
    match id {
        1 => Ok("App is the entry point. Calling run twice panics.".into()),
        2 => Ok(SOURCE_TWO.into()),
        _ => Err(format!("source [{id}] has no stored text")),
    }
}

const KNOWN: [&str; 2] = ["p/t/task/2026-11-29-other", "p/t/task/design/rollback.md"];

fn run(card: Value) -> Result<String, Vec<String>> {
    let sources = sources();
    let ctx = Context {
        question: "how do I start an app",
        date: "2026-11-29",
        sources: &sources,
        source_text: &text,
        link_exists: &|t: &str| KNOWN.contains(&t),
    };
    validate(&card, &ctx).map(|m| render(&m, &ctx))
}

#[test]
fn a_card_with_one_slot_renders_without_a_frame() {
    let out = run(json!({"verdict": [{"text": "call App::new().run()", "src": 1}]})).unwrap();
    assert_eq!(
        out,
        "how do I start an app  2026-11-29\n\nverdict  call App::new().run() [1]\nsource   [1] https://docs.rs/bevy/0.19.1/bevy/struct.App.html\n"
    );
}

#[test]
fn a_card_with_no_slot_is_refused() {
    assert!(
        run(json!({}))
            .unwrap_err()
            .iter()
            .any(|p| p.starts_with("card: no slot filled"))
    );
}

#[test]
fn an_empty_slot_object_is_refused() {
    let err = run(json!({"verdict": [{"text": "x"}], "breaks": {"empty": "none"}})).unwrap_err();
    assert!(
        err.iter()
            .any(|p| p.starts_with("breaks: leave the slot out")),
        "{err:?}"
    );
}

#[test]
fn a_copied_snippet_links_its_line_range() {
    let out = run(json!({"snippet": {"code": "fn main() {\n    App::new().run();\n}", "src": 2}}))
        .unwrap();
    assert!(out.contains("snippet  fn main() {\n             App::new().run();\n         }\n         ↳ https://github.com/o/r/blob/v1.0.0/src/lib.rs#L2-L4 [2]\n"), "{out}");
}

#[test]
fn written_code_is_refused_unless_composed() {
    let code = "[dependencies]\nbevy = \"0.19\"";
    let err = run(json!({"snippet": {"code": code, "src": 1}})).unwrap_err();
    assert!(err.iter().any(|p| p.contains("not verbatim")), "{err:?}");
    let out = run(json!({"snippet": {"code": code, "composed": true, "lang": "toml", "src": 1}}))
        .unwrap();
    assert!(out.contains("         ↳ toml · composed [1]\n"), "{out}");
}

#[test]
fn a_composed_snippet_needs_no_source() {
    let out = run(json!({"snippet": {"code": "x = 1", "composed": true}})).unwrap();
    assert!(
        out.ends_with("snippet  x = 1\n         ↳ composed\n"),
        "{out}"
    );
}

#[test]
fn a_paraphrased_quote_is_refused() {
    let err = run(json!({"breaks": [{"quote": "running twice panics", "src": 1}]})).unwrap_err();
    assert!(err.iter().any(|p| p.contains("not verbatim")));
    assert!(run(json!({"breaks": [{"quote": "Calling run   twice panics.", "src": 1}]})).is_ok());
}

#[test]
fn an_unsourced_claim_is_marked() {
    let out = run(json!({"how": [{"text": "do it"}]})).unwrap();
    assert!(out.contains("how      1. do it [unsourced]\n"), "{out}");
}

#[test]
fn no_section_is_capped() {
    let item = json!({"text": "word ".repeat(200).trim()});
    let many: Vec<Value> = (0..40).map(|_| item.clone()).collect();
    assert!(run(json!({"verdict": many.clone(), "how": many})).is_ok());
    let code = (0..60)
        .map(|i| format!("let x{i} = {i};"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(run(json!({"snippet": {"code": code, "composed": true}})).is_ok());
}

#[test]
fn a_multi_line_item_continues_under_its_text() {
    let out = run(json!({
        "verdict": [{"text": "first line\nsecond line", "src": 1}],
        "how": [{"text": "step\nmore of the step"}]
    }))
    .unwrap();
    assert!(
        out.contains("verdict  first line\n         second line [1]\nhow      1. step\n            more of the step [unsourced]\n"),
        "{out}"
    );
}

#[test]
fn see_renders_before_the_sources() {
    let out = run(json!({
        "verdict": [{"text": "x", "src": 1}],
        "see": ["p/t/task/2026-11-29-other", "p/t/task/design/rollback.md"]
    }))
    .unwrap();
    assert!(
        out.ends_with("see      p/t/task/2026-11-29-other\n         p/t/task/design/rollback.md\nsource   [1] https://docs.rs/bevy/0.19.1/bevy/struct.App.html\n"),
        "{out}"
    );
}

#[test]
fn a_link_to_nothing_is_refused() {
    let err = run(json!({"verdict": [{"text": "x"}], "see": ["p/t/task/gone"]})).unwrap_err();
    assert!(
        err.contains(&"see[0]: p/t/task/gone not found".to_string()),
        "{err:?}"
    );
    let err = run(json!({"how": [{"text": "a"}, {"text": "see [[p/t/task/gone]]"}]})).unwrap_err();
    assert!(
        err.contains(&"how[1]: [[p/t/task/gone]] not found".to_string()),
        "{err:?}"
    );
}

#[test]
fn copied_text_is_not_read_for_links() {
    let code = "let a = [[1]];";
    assert!(run(json!({"snippet": {"code": code, "composed": true}})).is_ok());
}

#[test]
fn links_lists_see_then_inline_targets_once() {
    let card = json!({
        "verdict": [{"text": "like [[p/t/task/design/rollback.md]] and [[p/t/task/2026-11-29-other]]"}],
        "see": ["p/t/task/2026-11-29-other"]
    });
    let sources = sources();
    let ctx = Context {
        question: "q",
        date: "d",
        sources: &sources,
        source_text: &text,
        link_exists: &|t: &str| KNOWN.contains(&t),
    };
    let expected = vec![
        "p/t/task/2026-11-29-other".to_string(),
        "p/t/task/design/rollback.md".to_string(),
    ];
    assert_eq!(links(&validate(&card, &ctx).unwrap()), expected);
    assert_eq!(json_links(&card), expected);
}

fn matrix(cell: &str) -> Value {
    let opt = |name: &str| json!({"name": name, "cells": {"cost": {"text": cell}, "precedent": {"none": true}}});
    json!({"shape": "matrix", "criteria": ["cost"], "options": [opt("a"), opt("b")], "verdict": {"option": "a", "text": "start here"}})
}

#[test]
fn a_matrix_cell_takes_any_amount_of_text() {
    assert!(run(matrix(&"word ".repeat(100))).is_ok());
    assert!(run(matrix("a sentence.\nAnd another line.")).is_ok());
}

#[test]
fn a_matrix_renders_the_verdict_then_one_block_per_option() {
    let out = run(matrix("cheap\nbut slow")).unwrap();
    assert_eq!(
        out,
        "question: how do I start an app\n\nverdict    a — start here\n\n── a ──\ncost       cheap\n           but slow\nprecedent  none found\n\n── b ──\ncost       cheap\n           but slow\nprecedent  none found\n\n"
    );
}

#[test]
fn a_multi_line_criterion_sits_beside_its_text() {
    let opt = |name: &str| json!({"name": name, "cells": {"cost\nper frame": {"text": "low", "src": 1}, "precedent": {"src": 2}}});
    let card = json!({"shape": "matrix", "criteria": ["cost\nper frame"], "options": [opt("a"), opt("b")], "verdict": {"option": "b", "text": "fine"}});
    let out = run(card).unwrap();
    assert!(
        out.contains("── a ──\ncost       low [1]\nper frame\nprecedent  [2]\n"),
        "{out}"
    );
}

#[test]
fn a_figure_of_words_only_is_refused() {
    let card = json!({"shape": "figure", "figure": ["just words", "more words", "and more"], "caption": {"text": "x", "src": 1}});
    let err = run(card).unwrap_err();
    assert!(
        err.iter().any(|p| p.contains("no drawing character")),
        "{err:?}"
    );
}

#[test]
fn a_figure_may_be_wide_and_long_with_labels_of_any_length() {
    let mut lines: Vec<String> = (0..50)
        .map(|i| {
            format!(
                "stage {i} holds the whole of this long label ─► {}",
                "x".repeat(100)
            )
        })
        .collect();
    lines.push("end".into());
    let card = json!({"shape": "figure", "figure": lines, "caption": {"text": "word ".repeat(40).trim(), "src": 1}});
    assert!(run(card).is_ok());
}

#[test]
fn a_figure_renders_indented_with_its_caption() {
    let card = json!({"shape": "figure", "figure": "a ─► b\n│\nc", "caption": {"text": "one arrow\nand a second line", "src": 1}, "see": ["p/t/task/2026-11-29-other"]});
    assert_eq!(
        run(card).unwrap(),
        "question: how do I start an app\n\n    a ─► b\n    │\n    c\n    one arrow\n    and a second line [1]\n\nsee      p/t/task/2026-11-29-other\n\n[1] https://docs.rs/bevy/0.19.1/bevy/struct.App.html\n"
    );
}

#[test]
fn shapes_follow_the_question() {
    for (q, s) in [
        ("how do I set up colliders with avian?", Shape::Card),
        ("how to set up colliders with avian", Shape::Card),
        ("what does Collider::trimesh_from_mesh do", Shape::Card),
        (
            "which techniques exist to simulate water flow",
            Shape::Matrix,
        ),
        (
            "what approaches are there for procedural terrain",
            Shape::Matrix,
        ),
        ("how does a flow field pathfinder work", Shape::Figure),
        (
            "how a flow-field pathfinder moves 200 agents",
            Shape::Figure,
        ),
    ] {
        assert_eq!(Shape::of_question(q), s, "{q}");
    }
}
