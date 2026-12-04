//! The index reads, against an index built over a fixture notes tree.

use std::fs;
use std::path::{Path, PathBuf};

use hresearch::{Card, Filter, Index, Layout};

struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    fn layout(&self) -> Layout {
        Layout::new(self.root.clone(), self.root.join(".cache"))
    }

    fn open(&self) -> Index {
        Index::open(&self.layout()).unwrap()
    }

    fn dir(&self, task: &str, stem: &str) -> String {
        self.layout()
            .notes()
            .join(task)
            .join("research/sources")
            .join(stem)
            .display()
            .to_string()
    }
}

fn card(
    root: &Path,
    task: &str,
    stem: &str,
    shape: &str,
    question: &str,
    url: &str,
    tags: &[&str],
) {
    let research = root
        .join("fun_repos/hobby-mimisbrunnr/notes")
        .join(task)
        .join("research");
    let dir = research.join("sources").join(stem);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("question.txt"), question).unwrap();
    fs::write(
        dir.join("card.json"),
        format!(r#"{{"shape": "{shape}", "verdict": ["{question}"]}}"#),
    )
    .unwrap();
    fs::write(
        dir.join("sources.json"),
        format!(r#"[{{"id": 1, "url": "{url}"}}]"#),
    )
    .unwrap();
    let tags: Vec<String> = tags.iter().map(|t| format!("\"{t}\"")).collect();
    fs::write(dir.join("tags.json"), format!("[{}]", tags.join(", "))).unwrap();
    fs::write(research.join(format!("{stem}.hresearch")), question).unwrap();
}

const TILEMAP: &str = "https://docs.rs/bevy/0.19.1/bevy/sprite/struct.TilemapChunk.html";
const AVIAN: &str = "https://docs.rs/avian3d/0.4.0/avian3d/struct.Gravity.html";

fn fixture(name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("hresearch-index-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    card(
        &root,
        "p1/t/k",
        "2026-10-01-tilemap-grid",
        "card",
        "how to draw a tilemap grid",
        TILEMAP,
        &["grid", "tilemap"],
    );
    card(
        &root,
        "p1/t/k",
        "2026-10-05-tile-texture",
        "card",
        "how to texture the tiles",
        TILEMAP,
        &["tilemap"],
    );
    card(
        &root,
        "p2/t2/k2",
        "2026-11-01-gravity",
        "matrix",
        "which ways to turn off gravity exist",
        AVIAN,
        &["physics"],
    );
    card(
        &root,
        "p2/t2/k2",
        "2026-11-02-wrong",
        "card",
        "a wrong tilemap answer",
        TILEMAP,
        &["tilemap"],
    );
    let retracted = root.join("fun_repos/hobby-mimisbrunnr/notes/p2/t2/k2/research/sources/2026-11-02-wrong/retracted.json");
    fs::write(retracted, r#"{"reason": "wrong"}"#).unwrap();
    Fixture { root }
}

fn stems(cards: &[Card]) -> Vec<&str> {
    cards
        .iter()
        .map(|c| c.dir.rsplit('/').next().unwrap())
        .collect()
}

#[test]
fn an_index_of_another_schema_is_rebuilt() {
    let f = fixture("schema");
    let path = f.layout().index_path();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"").unwrap();
    assert_eq!(f.open().cards(&Filter::default()).unwrap().len(), 3);
}

#[test]
fn unfiltered_cards_are_newest_first_without_retracted() {
    let f = fixture("all");
    let cards = f.open().cards(&Filter::default()).unwrap();
    assert_eq!(
        stems(&cards),
        [
            "2026-11-01-gravity",
            "2026-10-05-tile-texture",
            "2026-10-01-tilemap-grid"
        ]
    );
    assert_eq!(cards[2].tags, ["grid", "tilemap"]);
    assert_eq!(cards[2].krate.as_deref(), Some("bevy"));
    assert_eq!(cards[2].location(), "p1/t/k");
}

#[test]
fn every_tag_filter_must_match() {
    let f = fixture("tags");
    let index = f.open();
    let both = Filter {
        tags: vec!["tilemap".into(), "grid".into()],
        ..Filter::default()
    };
    assert_eq!(
        stems(&index.cards(&both).unwrap()),
        ["2026-10-01-tilemap-grid"]
    );
    let one = Filter {
        tags: vec!["tilemap".into()],
        ..Filter::default()
    };
    assert_eq!(
        stems(&index.cards(&one).unwrap()),
        ["2026-10-05-tile-texture", "2026-10-01-tilemap-grid"]
    );
}

#[test]
fn shape_and_date_range_narrow_the_list() {
    let f = fixture("shape");
    let index = f.open();
    let matrix = Filter {
        shape: Some("matrix".into()),
        ..Filter::default()
    };
    assert_eq!(
        stems(&index.cards(&matrix).unwrap()),
        ["2026-11-01-gravity"]
    );
    let october = Filter {
        from: Some("2026-10-02".into()),
        to: Some("2026-10-31".into()),
        ..Filter::default()
    };
    assert_eq!(
        stems(&index.cards(&october).unwrap()),
        ["2026-10-05-tile-texture"]
    );
}

#[test]
fn search_terms_match_question_and_tags_by_prefix() {
    let f = fixture("search");
    let index = f.open();
    let grav = Filter {
        terms: "grav".into(),
        ..Filter::default()
    };
    assert_eq!(stems(&index.cards(&grav).unwrap()), ["2026-11-01-gravity"]);
    let physics = Filter {
        terms: "physics".into(),
        ..Filter::default()
    };
    assert_eq!(
        stems(&index.cards(&physics).unwrap()),
        ["2026-11-01-gravity"]
    );
}

fn source_text(f: &Fixture, task: &str, stem: &str, text: &str) {
    fs::write(Path::new(&f.dir(task, stem)).join("1.txt"), text).unwrap();
}

fn search(index: &Index, terms: &str) -> Vec<String> {
    let filter = Filter {
        terms: terms.into(),
        ..Filter::default()
    };
    let cards = index.cards(&filter).unwrap();
    stems(&cards).into_iter().map(String::from).collect()
}

#[test]
fn search_finds_a_card_by_the_text_of_its_source() {
    let f = fixture("source-text");
    source_text(
        &f,
        "p1/t/k",
        "2026-10-05-tile-texture",
        "margin: UiRect::top(px(5))",
    );
    let index = f.open();
    assert_eq!(search(&index, "uirect"), ["2026-10-05-tile-texture"]);
    assert_eq!(
        search(&index, "texture margin"),
        ["2026-10-05-tile-texture"]
    );
    assert!(search(&index, "gravity margin").is_empty());
}

#[test]
fn search_matches_inside_a_word() {
    let f = fixture("inside-word");
    assert_eq!(search(&f.open(), "ravit"), ["2026-11-01-gravity"]);
}

#[test]
fn a_word_under_three_letters_matches_at_the_start_of_a_word() {
    let f = fixture("short-word");
    let index = f.open();
    assert!(search(&index, "av").contains(&"2026-11-01-gravity".to_string()));
    assert!(search(&index, "ty").is_empty());
    assert_eq!(search(&index, "ravit of"), ["2026-11-01-gravity"]);
    assert!(search(&index, "ravit zz").is_empty());
}

#[test]
fn cards_matching_in_their_own_text_come_before_source_matches() {
    let f = fixture("match-order");
    source_text(
        &f,
        "p2/t2/k2",
        "2026-11-01-gravity",
        &"texture ".repeat(500),
    );
    assert_eq!(
        search(&f.open(), "texture"),
        ["2026-10-05-tile-texture", "2026-11-01-gravity"]
    );
}

#[test]
fn a_binary_source_is_not_searched() {
    let f = fixture("binary-source");
    source_text(&f, "p2/t2/k2", "2026-11-01-gravity", "%PDF-1.5 \0 quokka");
    assert!(search(&f.open(), "quokka").is_empty());
}

#[test]
fn a_removed_card_is_not_found_by_its_source_text() {
    let f = fixture("removed-source");
    source_text(&f, "p2/t2/k2", "2026-11-01-gravity", "quokka");
    assert_eq!(search(&f.open(), "quokka"), ["2026-11-01-gravity"]);
    fs::remove_dir_all(f.dir("p2/t2/k2", "2026-11-01-gravity")).unwrap();
    assert!(search(&f.open(), "quokka").is_empty());
}

#[test]
fn tag_vocabulary_counts_unretracted_cards() {
    let f = fixture("vocab");
    assert_eq!(
        f.open().tags().unwrap(),
        [
            ("tilemap".to_string(), 2),
            ("grid".to_string(), 1),
            ("physics".to_string(), 1)
        ]
    );
}

#[test]
fn related_cards_share_a_source_tag_crate_or_task() {
    let f = fixture("related");
    let index = f.open();
    let cards = index.cards(&Filter::default()).unwrap();
    let grid = cards
        .iter()
        .find(|c| c.dir == f.dir("p1/t/k", "2026-10-01-tilemap-grid"))
        .unwrap();
    let related = index.related(grid).unwrap();
    assert_eq!(related.len(), 1);
    assert_eq!(
        related[0].reasons(),
        "1 source · tag tilemap · same task · bevy"
    );
}

#[test]
fn set_tags_is_seen_on_the_next_open() {
    let f = fixture("set");
    let file = f
        .layout()
        .notes()
        .join("p1/t/k/research/2026-10-05-tile-texture.hresearch");
    assert_eq!(
        hresearch::set_tags(&file, &["ground".into()], false).unwrap(),
        ["ground", "tilemap"]
    );
    let ground = Filter {
        tags: vec!["ground".into()],
        ..Filter::default()
    };
    assert_eq!(
        stems(&f.open().cards(&ground).unwrap()),
        ["2026-10-05-tile-texture"]
    );
}

#[test]
fn a_card_lists_the_cards_linking_to_it() {
    let f = fixture("links");
    let notes = f.layout().notes();
    fs::write(
        notes.join("p2/t2/k2/research/sources/2026-11-01-gravity/card.json"),
        r#"{"shape": "matrix", "verdict": {"text": "like [[p1/t/k/2026-10-01-tilemap-grid]]"}, "see": ["p1/t/k/design/notes.md"]}"#,
    )
    .unwrap();
    let index = f.open();
    let all = index.cards(&Filter::default()).unwrap();
    let grid = all
        .iter()
        .find(|c| c.dir == f.dir("p1/t/k", "2026-10-01-tilemap-grid"))
        .unwrap();
    assert_eq!(grid.target(), "p1/t/k/2026-10-01-tilemap-grid");
    assert_eq!(
        stems(&index.linked_from(grid).unwrap()),
        ["2026-11-01-gravity"]
    );
    let texture = all
        .iter()
        .find(|c| c.dir == f.dir("p1/t/k", "2026-10-05-tile-texture"))
        .unwrap();
    assert!(index.linked_from(texture).unwrap().is_empty());
    let by_file = Filter {
        links_to: Some("p1/t/k/design/notes.md".into()),
        ..Filter::default()
    };
    assert_eq!(
        stems(&index.cards(&by_file).unwrap()),
        ["2026-11-01-gravity"]
    );
}
