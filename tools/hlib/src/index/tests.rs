//! The index reads, checked against an index the real `hresearch refresh` builds over
//! a fixture notes tree.

use super::*;
use std::fs;
use std::process::Command;

struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Fixture {
    fn notes(&self) -> PathBuf {
        self.root.join("fun_repos/hobby-mimisbrunnr/notes")
    }

    fn index(&self) -> PathBuf {
        self.root.join(".cache/hresearch/index.sqlite")
    }

    fn dir(&self, task: &str, stem: &str) -> String {
        self.notes()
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
    let root = std::env::temp_dir().join(format!("hlib-test-{}-{name}", std::process::id()));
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
    let hresearch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bin/hresearch");
    let status = Command::new(hresearch)
        .arg("refresh")
        .env("HOME", &root)
        .env("XDG_CACHE_HOME", root.join(".cache"))
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(status.success());
    Fixture { root }
}

fn stems(cards: &[Card]) -> Vec<&str> {
    cards
        .iter()
        .map(|c| c.dir.rsplit('/').next().unwrap())
        .collect()
}

#[test]
fn open_rejects_another_schema() {
    let f = fixture("schema");
    let path = f.root.join("old.sqlite");
    Connection::open(&path)
        .unwrap()
        .execute_batch("PRAGMA user_version = 2")
        .unwrap();
    let err = Index::open(&path).err().unwrap();
    assert_eq!(
        err,
        "index schema 2, expected 3: reinstall hlib or hresearch"
    );
}

#[test]
fn unfiltered_cards_are_newest_first_without_retracted() {
    let f = fixture("all");
    let index = Index::open(&f.index()).unwrap();
    let cards = index.cards(&Filter::default()).unwrap();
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
    let index = Index::open(&f.index()).unwrap();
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
    let index = Index::open(&f.index()).unwrap();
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
    let index = Index::open(&f.index()).unwrap();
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

#[test]
fn tag_vocabulary_counts_unretracted_cards() {
    let f = fixture("vocab");
    let index = Index::open(&f.index()).unwrap();
    let tags = index.tags().unwrap();
    assert_eq!(
        tags,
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
    let index = Index::open(&f.index()).unwrap();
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
