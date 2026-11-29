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

fn run(card: Value) -> Result<String, Vec<String>> {
    let sources = sources();
    let ctx = Context {
        question: "how do I start an app",
        date: "2026-11-29",
        sources: &sources,
        source_text: &text,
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
fn item_counts_are_capped() {
    let item = json!({"text": "x"});
    let five: Vec<Value> = (0..5).map(|_| item.clone()).collect();
    let eleven: Vec<Value> = (0..11).map(|_| item.clone()).collect();
    assert!(run(json!({"verdict": five})).is_err());
    assert!(run(json!({"how": eleven})).is_err());
    let long = "word ".repeat(80);
    assert!(run(json!({"verdict": [{"text": long.trim()}]})).is_ok());
}

fn matrix(cell: &str) -> Value {
    let opt = |name: &str| json!({"name": name, "cells": {"cost": {"text": cell}, "precedent": {"none": true}}});
    json!({"shape": "matrix", "criteria": ["cost"], "options": [opt("a"), opt("b")], "verdict": {"option": "a", "text": "start here"}})
}

#[test]
fn a_matrix_cell_allows_eight_words() {
    assert!(run(matrix("one two three four five six seven eight")).is_ok());
    let err = run(matrix("one two three four five six seven eight nine")).unwrap_err();
    assert!(err.iter().any(|p| p.contains("exceeds 8 words")), "{err:?}");
}

#[test]
fn a_matrix_renders_its_table() {
    let out = run(matrix("cheap")).unwrap();
    assert_eq!(
        out,
        "question: how do I start an app\n\n          | a          | b          |\ncost      | cheap      | cheap      |\nprecedent | none found | none found |\nverdict   | start here |            |\n\n"
    );
}

#[test]
fn a_figure_of_prose_is_refused() {
    let card = json!({"shape": "figure", "figure": ["a ─► b", "this line is a sentence of many words", "c"], "caption": {"text": "x", "src": 1}});
    let err = run(card).unwrap_err();
    assert!(err.iter().any(|p| p.contains("is prose")), "{err:?}");
}

#[test]
fn a_figure_renders_indented_with_its_caption() {
    let card = json!({"shape": "figure", "figure": "a ─► b\n│\nc", "caption": {"text": "one arrow", "src": 1}});
    assert_eq!(
        run(card).unwrap(),
        "question: how do I start an app\n\n    a ─► b\n    │\n    c\n    one arrow [1]\n\n[1] https://docs.rs/bevy/0.19.1/bevy/struct.App.html\n"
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
