//! The `hresearch` binary end to end, over a fixture home with its own notes tree and cache.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use hresearch::{Filter, Index, Layout, SymbolKind};

struct Home {
    root: PathBuf,
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Home {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("hresearch-cli-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("fixtures")).unwrap();
        fs::write(
            root.join("fixtures/page.html"),
            "<html><body>\n<p>A collider without a rigid&nbsp;body is <code>treated</code> as <code>static</code>.</p>\n</body></html>\n",
        )
        .unwrap();
        fs::write(
            root.join("fixtures/example.rs"),
            "fn setup() {\n    commands.spawn((\n        RigidBody::Dynamic,\n        Collider::cuboid(1.0, 1.0, 1.0),\n    ));\n}\n",
        )
        .unwrap();
        Self { root }
    }

    fn task(&self, task: &str) -> (PathBuf, PathBuf) {
        let wt = self.root.join("fun_worktrees").join(task);
        let notes = self.notes().join(task);
        fs::create_dir_all(wt.join("src/deep")).unwrap();
        fs::create_dir_all(&notes).unwrap();
        (wt, notes)
    }

    fn notes(&self) -> PathBuf {
        self.root.join("fun_repos/hobby-mimisbrunnr/notes")
    }

    fn layout(&self) -> Layout {
        Layout::new(self.root.clone(), self.root.join(".cache"))
    }

    fn url(&self, fixture: &str) -> String {
        format!(
            "file://{}",
            self.root.join("fixtures").join(fixture).display()
        )
    }

    fn run(&self, cwd: &Path, args: &[&str], stdin: Option<&str>) -> Out {
        let mut child = Command::new(env!("CARGO_BIN_EXE_hresearch"))
            .args(args)
            .current_dir(cwd)
            .env("HOME", &self.root)
            .env("XDG_CACHE_HOME", self.root.join(".cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(input) = stdin {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
        }
        drop(child.stdin.take());
        let out = child.wait_with_output().unwrap();
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn new_dir(&self, cwd: &Path, question: &str) -> PathBuf {
        let out = self.run(cwd, &["new", question], None);
        assert_eq!(out.code, 0, "{}", out.stderr);
        PathBuf::from(out.stdout.trim())
    }
}

const OK_CARD: &str = r#"{
  "verdict": [{"text": "Add Collider + RigidBody to the entity", "src": 2}],
  "how": [{"text": "spawn with RigidBody and Collider", "src": 2}],
  "snippet": {"code": "commands.spawn((\n    RigidBody::Dynamic,\n    Collider::cuboid(1.0, 1.0, 1.0),\n));", "src": 2},
  "breaks": [{"quote": "A collider without a rigid body is treated as static.", "src": 1}]
}"#;

fn rendered(dir: &Path) -> PathBuf {
    let stem = dir.file_name().unwrap().to_string_lossy().into_owned();
    dir.parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("{stem}.hresearch"))
}

#[test]
fn new_outside_a_task_exits_2() {
    let home = Home::new("outside");
    assert_eq!(
        home.run(&home.root, &["new", "orphan question"], None).code,
        2
    );
}

#[test]
fn a_card_is_fetched_rendered_and_checked() {
    let home = Home::new("card");
    let (wt, notes) = home.task("p/t/k");
    let dir = home.new_dir(
        &wt.join("src/deep"),
        "how do I set up colliders with avian?",
    );
    assert!(dir.starts_with(notes.join("research/sources")));
    assert_eq!(fs::read_to_string(dir.join("shape.txt")).unwrap(), "card\n");
    let d = dir.to_str().unwrap();
    assert_eq!(
        home.run(&wt, &["fetch", d, &home.url("page.html")], None)
            .code,
        0
    );
    assert_eq!(
        home.run(&wt, &["fetch", d, &home.url("example.rs")], None)
            .code,
        0
    );
    let text = fs::read_to_string(dir.join("1.txt")).unwrap();
    assert!(
        text.replace('\u{a0}', " ")
            .contains("rigid body is treated as static"),
        "{text}"
    );
    let again = home.run(&wt, &["fetch", d, &home.url("page.html")], None);
    assert!(again.stdout.starts_with("[1] "), "{}", again.stdout);

    let out = home.run(&wt, &["render", d, "-"], Some(OK_CARD));
    assert_eq!(out.code, 0, "{}", out.stderr);
    let file = rendered(&dir);
    let body = fs::read_to_string(&file).unwrap();
    assert!(!body.contains('│') && !body.contains('┌'), "{body}");
    for label in [
        "\nverdict  ",
        "\nhow      1. ",
        "\nsnippet  ",
        "\nbreaks   \"",
        "\nsource   [1] ",
    ] {
        assert!(body.contains(label), "{label:?} in {body}");
    }

    let check = home.run(
        &wt,
        &["check", file.to_str().unwrap(), "--require", "breaks"],
        None,
    );
    assert_eq!(check.code, 0, "{}", check.stderr);
    assert!(
        check
            .stdout
            .starts_with("shape: card\nslots: verdict how snippet breaks\n"),
        "{}",
        check.stdout
    );
    fs::write(&file, body.replace("entity", "thing")).unwrap();
    let edited = home.run(&wt, &["check", file.to_str().unwrap()], None);
    assert_eq!(edited.code, 1);
    assert!(
        edited.stderr.contains("differs from its card.json"),
        "{}",
        edited.stderr
    );
}

#[test]
fn render_refuses_another_shape_than_the_question_called_for() {
    let home = Home::new("shape");
    let (wt, _) = home.task("p/t/k");
    let dir = home.new_dir(&wt, "which techniques exist to simulate water flow");
    let out = home.run(
        &wt,
        &["render", dir.to_str().unwrap(), "-"],
        Some(r#"{"verdict": [{"text": "x"}]}"#),
    );
    assert_eq!(out.code, 1);
    assert!(
        out.stderr
            .contains("the question called for matrix, got card"),
        "{}",
        out.stderr
    );
}

#[test]
fn another_tasks_dir_is_refused_and_left_untouched() {
    let home = Home::new("cross");
    let (wt_a, _) = home.task("p/t/a");
    let (wt_b, notes_b) = home.task("p/t/b");
    let dir = home.new_dir(&wt_a, "how do I spawn");
    let d = dir.to_str().unwrap();
    assert_eq!(
        home.run(&wt_b, &["fetch", d, &home.url("page.html")], None)
            .code,
        2
    );
    assert_eq!(home.run(&wt_b, &["render", d, "-"], Some(OK_CARD)).code, 2);
    assert!(!dir.join("sources.json").exists());
    let ghost = notes_b.join("research/sources/ghost");
    assert_eq!(
        home.run(
            &wt_b,
            &["fetch", ghost.to_str().unwrap(), &home.url("page.html")],
            None
        )
        .code,
        2
    );
    assert!(!ghost.exists());
}

fn fixture_card(
    home: &Home,
    project: &str,
    stem: &str,
    question: &str,
    urls: &[&str],
    card: &str,
) -> PathBuf {
    let research = home.notes().join(project).join("topic/task/research");
    let dir = research.join("sources").join(stem);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("question.txt"), format!("{question}\n")).unwrap();
    let sources: Vec<String> = urls
        .iter()
        .enumerate()
        .map(|(i, u)| {
            format!(
                r#"{{"id": {}, "url": "{u}", "fetched": "2026-10-02T00:00:00Z"}}"#,
                i + 1
            )
        })
        .collect();
    fs::write(dir.join("sources.json"), format!("[{}]", sources.join(","))).unwrap();
    fs::write(dir.join("card.json"), card).unwrap();
    fs::write(research.join(format!("{stem}.hresearch")), "rendered\n").unwrap();
    dir
}

fn library(home: &Home) -> PathBuf {
    fixture_card(
        home,
        "sa",
        "2026-10-01-tilemap-grid",
        "how to draw a tilemap grid",
        &[
            "https://github.com/bevyengine/bevy/blob/v0.19.1/examples/2d/tilemap_chunk.rs",
            "https://docs.rs/bevy/0.19.1/bevy/sprite_render/struct.TilemapChunk.html",
            "https://github.com/bevyengine/bevy/blob/v0.19.1/crates/bevy_sprite_render/src/lib.rs",
        ],
        r#"{"verdict":[{"text":"use the chunk","src":1}]}"#,
    );
    fixture_card(
        home,
        "sb",
        "2026-10-02-avian-gravity",
        "how to turn off gravity",
        &[
            "https://github.com/avianphysics/avian/blob/v0.7.0/crates/avian2d/src/lib.rs",
            "https://docs.rs/avian2d/0.7.0/avian2d/struct.GravityScale.html",
        ],
        r#"{"verdict":[{"text":"set the scale to zero","src":2}]}"#,
    );
    fixture_card(
        home,
        "sb",
        "2026-10-03-unpinned-thing",
        "how to frobnicate widgets",
        &[
            "https://docs.rs/frob/latest/frob/struct.Widget.html",
            "https://github.com/o/frob/blob/main/src/lib.rs",
        ],
        r#"{"verdict":[{"text":"call frobnicate","src":1}]}"#,
    );
    fixture_card(
        home,
        "sb",
        "2026-10-04-which-physics",
        "which physics approaches exist",
        &["https://docs.rs/avian2d/0.7.0/avian2d/index.html"],
        r#"{"shape":"matrix","options":[{"name":"avian"}]}"#,
    );
    let unrendered = home
        .notes()
        .join("sb/topic/task/research/sources/2026-10-05-unrendered-question");
    fs::create_dir_all(&unrendered).unwrap();
    fs::write(
        unrendered.join("question.txt"),
        "an unrendered quokka question\n",
    )
    .unwrap();
    fs::write(unrendered.join("card.json"), "{}").unwrap();
    let wt = home.root.join("fun_worktrees/sw/topic/task");
    fs::create_dir_all(wt.join("game")).unwrap();
    write_lock(&wt, "0.19.1");
    wt
}

fn write_lock(wt: &Path, bevy: &str) {
    let lock = format!(
        "version = 4\n\n[[package]]\nname = \"bevy\"\nversion = \"{bevy}\"\n\n[[package]]\nname = \"avian2d\"\nversion = \"0.7.0\"\n\n[[package]]\nname = \"frob\"\nversion = \"1.0.0\"\n"
    );
    fs::write(wt.join("game/Cargo.lock"), lock).unwrap();
}

#[test]
fn search_finds_every_project_with_its_crate_and_lock_tag() {
    let home = Home::new("search");
    let wt = library(&home);
    let search = |cwd: &Path, args: &[&str]| {
        let mut all = vec!["search"];
        all.extend_from_slice(args);
        home.run(cwd, &all, None)
    };
    assert!(
        search(&home.root, &["tilemap"])
            .stdout
            .contains(" card bevy@0.19.1 - how to draw a tilemap grid  ")
    );
    assert!(
        search(&home.root, &["gravity"])
            .stdout
            .contains(" avian2d@0.7.0 ")
    );
    assert!(
        search(&wt, &["frobnicate"])
            .stdout
            .contains(" frob@unpinned unpinned ")
    );
    assert!(
        search(&wt, &["tilemap"])
            .stdout
            .contains(" bevy@0.19.1 current ")
    );
    write_lock(&wt, "0.18.0");
    assert!(
        search(&wt, &["tilemap"])
            .stdout
            .contains(" bevy@0.19.1 other-version ")
    );
    assert!(
        search(&home.root, &["tile"])
            .stdout
            .contains("tilemap grid")
    );
    assert!(
        search(&home.root, &["GravityScale"])
            .stdout
            .contains("turn off gravity")
    );
    assert_eq!(search(&home.root, &["quokka"]).code, 1);
    assert_eq!(
        search(&home.root, &["--project", "sb"])
            .stdout
            .lines()
            .count(),
        3
    );
    assert_eq!(
        search(&home.root, &["--shape", "matrix", "--project", "sb"])
            .stdout
            .lines()
            .count(),
        1
    );
    assert_eq!(
        search(&home.root, &["--crate", "avian2d@0.7.0"])
            .stdout
            .lines()
            .count(),
        2
    );
    let none = search(&home.root, &["zzznothing"]);
    assert_eq!((none.code, none.stdout.as_str()), (1, ""));
}

#[test]
fn search_follows_edits_and_removals_without_a_rebuild() {
    let home = Home::new("refresh");
    library(&home);
    assert_eq!(
        home.run(&home.root, &["search", "frobnicate"], None).code,
        0
    );
    let q = home
        .notes()
        .join("sb/topic/task/research/sources/2026-10-02-avian-gravity/question.txt");
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(&q, "how to switch gravity off entirely\n").unwrap();
    assert!(
        home.run(&home.root, &["search", "gravity"], None)
            .stdout
            .contains("switch gravity off entirely")
    );
    let research = home.notes().join("sb/topic/task/research");
    fs::remove_dir_all(research.join("sources/2026-10-03-unpinned-thing")).unwrap();
    fs::remove_file(research.join("2026-10-03-unpinned-thing.hresearch")).unwrap();
    assert_eq!(
        home.run(&home.root, &["search", "frobnicate"], None).code,
        1
    );
}

#[test]
fn stale_lists_cards_pinned_below_the_lock() {
    let home = Home::new("stale");
    let wt = library(&home);
    write_lock(&wt, "0.19.2");
    let out = home.run(&wt, &["stale"], None);
    assert!(
        out.stdout
            .contains("card bevy@0.19.1 -> 0.19.2 how to draw a tilemap grid  "),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("avian2d"));
    let lock = wt.join("game/Cargo.lock");
    assert_eq!(
        home.run(
            &home.root,
            &["stale", "--lock", lock.to_str().unwrap()],
            None
        )
        .stdout,
        out.stdout
    );
    write_lock(&wt, "0.19.1");
    let quiet = home.run(&wt, &["stale"], None);
    assert_eq!((quiet.code, quiet.stdout.as_str()), (1, ""));
    assert_eq!(home.run(&home.root, &["stale"], None).code, 2);
}

#[test]
fn a_retracted_card_is_hidden_until_the_file_is_removed() {
    let home = Home::new("retract");
    let wt = library(&home);
    let file = home
        .notes()
        .join("sa/topic/task/research/2026-10-01-tilemap-grid.hresearch");
    let missing = home
        .notes()
        .join("sa/topic/task/research/no-such-card.hresearch");
    assert_eq!(
        home.run(
            &home.root,
            &["retract", missing.to_str().unwrap(), "x"],
            None
        )
        .code,
        1
    );
    assert_eq!(
        home.run(&home.root, &["retract", file.to_str().unwrap(), " "], None)
            .code,
        2
    );
    assert_eq!(
        home.run(
            &home.root,
            &["retract", file.to_str().unwrap(), "wrong: fixture"],
            None
        )
        .code,
        0
    );
    assert!(
        !home
            .run(&home.root, &["search", "tilemap"], None)
            .stdout
            .contains("tilemap grid")
    );
    let index = Index::open(&home.layout()).unwrap();
    assert!(index.symbols("TilemapChunk", &wt).unwrap().is_empty());
    let dir = home
        .notes()
        .join("sa/topic/task/research/sources/2026-10-01-tilemap-grid");
    let kept: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("retracted.json")).unwrap()).unwrap();
    assert_eq!(kept["reason"], "wrong: fixture");
    fs::remove_file(dir.join("retracted.json")).unwrap();
    assert!(
        home.run(&home.root, &["search", "tilemap"], None)
            .stdout
            .contains("tilemap grid")
    );
}

#[test]
fn symbols_carry_kind_container_and_line() {
    let home = Home::new("symbols");
    let wt = library(&home);
    fixture_card(
        &home,
        "sa",
        "2026-10-06-line-card",
        "how to place a line marker",
        &["https://docs.rs/bevy/0.19.1/bevy/enum.LineMarker.html"],
        r#"{"verdict":[{"text":"use it","src":1}]}"#,
    );
    fs::write(
        home.notes()
            .join("sa/topic/task/research/2026-10-06-line-card.hresearch"),
        "one\ntwo\nuse LineMarker here\n",
    )
    .unwrap();
    let index = Index::open(&home.layout()).unwrap();
    let chunk = index.symbols("TilemapChunk", &wt).unwrap();
    let names: Vec<&str> = chunk.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["TilemapChunk"]);
    assert_eq!(chunk[0].kind, SymbolKind::Struct);
    assert_eq!(chunk[0].container, "sa/task bevy@0.19.1 current");
    let marker = index.symbols("LineMarker", &wt).unwrap();
    assert_eq!((marker[0].kind, marker[0].line), (SymbolKind::Enum, 2));
    assert!(index.symbols("zzznothing", &wt).unwrap().is_empty());
}

#[test]
fn tags_are_sorted_validated_counted_and_searchable() {
    let home = Home::new("tags");
    library(&home);
    let file = home
        .notes()
        .join("sa/topic/task/research/2026-10-01-tilemap-grid.hresearch");
    let f = file.to_str().unwrap();
    let dir = home
        .notes()
        .join("sa/topic/task/research/sources/2026-10-01-tilemap-grid");
    let out = home.run(&home.root, &["tag", f, "tilemap", "grid", "tilemap"], None);
    assert_eq!(out.stdout, "grid tilemap\n");
    assert_eq!(
        fs::read_to_string(dir.join("tags.json")).unwrap(),
        "[\"grid\", \"tilemap\"]\n"
    );
    assert_eq!(home.run(&home.root, &["tag", f, "Bad Tag"], None).code, 2);
    let missing = home
        .notes()
        .join("sa/topic/task/research/no-such-card.hresearch");
    assert_eq!(
        home.run(&home.root, &["tag", missing.to_str().unwrap(), "x"], None)
            .code,
        1
    );
    let gravity = home
        .notes()
        .join("sb/topic/task/research/sources/2026-10-02-avian-gravity");
    home.run(
        &home.root,
        &["tag", gravity.to_str().unwrap(), "tilemap"],
        None,
    );
    assert_eq!(
        home.run(&home.root, &["tags"], None).stdout,
        "2\ttilemap\n1\tgrid\n"
    );
    assert_eq!(
        home.run(&home.root, &["search", "--tag", "grid"], None)
            .stdout
            .lines()
            .count(),
        1
    );
    home.run(&home.root, &["tag", "--remove", f, "grid"], None);
    assert_eq!(
        home.run(&home.root, &["search", "--tag", "grid"], None)
            .stdout,
        ""
    );
    let index = Index::open(&home.layout()).unwrap();
    let cards = index
        .cards(&Filter {
            tags: vec!["tilemap".into()],
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(cards.len(), 2);
}

#[test]
fn a_seed_stores_pinned_sources_so_they_are_served_without_a_request() {
    let home = Home::new("seed");
    let (wt, notes) = home.task("p/t/k");
    let pinned = "https://docs.rs/bevy/0.19.1/src/bevy/example.rs.html";
    let latest = "https://docs.rs/frob/latest/frob/index.html";
    let range = "https://docs.rs/bevy/0.19/bevy/index.html";
    let seed = home.new_dir(&wt, "how do I seed a collider card");
    fs::write(
        seed.join("1.txt"),
        "A collider without a rigid body is treated as static.",
    )
    .unwrap();
    fs::write(seed.join("2.txt"), "frob").unwrap();
    fs::write(seed.join("3.txt"), "range").unwrap();
    let sources = format!(
        r#"[{{"id":1,"url":"{pinned}","fetched":"x"}},{{"id":2,"url":"{latest}","fetched":"x"}},{{"id":3,"url":"{range}","fetched":"x"}}]"#
    );
    fs::write(seed.join("sources.json"), sources).unwrap();
    let card =
        r#"{"breaks":[{"quote":"A collider without a rigid body is treated as static.","src":1}]}"#;
    assert_eq!(
        home.run(&wt, &["render", seed.to_str().unwrap(), "-"], Some(card))
            .code,
        0
    );

    let out = home.run(
        &wt,
        &[
            "new",
            "--seed",
            rendered(&seed).to_str().unwrap(),
            "how do I reuse a seed",
        ],
        None,
    );
    assert_eq!(out.stdout.lines().count(), 1);
    assert!(
        out.stderr.contains(&format!("seed: cached {pinned}")),
        "{}",
        out.stderr
    );
    assert!(out.stderr.contains(&format!("seed: fetch again {latest}")));
    assert!(out.stderr.contains(&format!("seed: fetch again {range}")));
    let next = PathBuf::from(out.stdout.trim());
    let fetched = home.run(&wt, &["fetch", next.to_str().unwrap(), pinned], None);
    assert!(
        fetched.stdout.trim_end().ends_with("(cached)"),
        "{}",
        fetched.stdout
    );
    assert_eq!(
        fs::read(next.join("1.txt")).unwrap(),
        fs::read(seed.join("1.txt")).unwrap()
    );
    assert_eq!(
        home.run(&wt, &["render", next.to_str().unwrap(), "-"], Some(card))
            .code,
        0
    );

    let before = fs::read_dir(notes.join("research/sources"))
        .unwrap()
        .count();
    assert_eq!(
        home.run(
            &wt,
            &["new", "--seed", "/nonexistent/x.hresearch", "q"],
            None
        )
        .code,
        1
    );
    assert_eq!(
        fs::read_dir(notes.join("research/sources"))
            .unwrap()
            .count(),
        before
    );
    home.run(
        &wt,
        &["fetch", next.to_str().unwrap(), &home.url("page.html")],
        None,
    );
    assert_eq!(
        fs::read_dir(home.root.join(".cache/hresearch/sources"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn refresh_prints_nothing_and_builds_the_current_schema() {
    let home = Home::new("schema");
    library(&home);
    let out = home.run(&home.root, &["refresh"], None);
    assert_eq!((out.code, out.stdout.as_str()), (0, ""));
    let conn = rusqlite_free_version(&home.root.join(".cache/hresearch/index.sqlite"));
    assert_eq!(conn, hresearch::SCHEMA_VERSION);
}

fn rusqlite_free_version(path: &Path) -> i64 {
    let bytes = fs::read(path).unwrap();
    let field: [u8; 4] = bytes[60..64].try_into().unwrap();
    i64::from(i32::from_be_bytes(field))
}

#[test]
fn cards_of_one_run_link_to_each_other_and_to_notes_files() {
    let home = Home::new("links");
    let (wt, notes) = home.task("p/t/k");
    let first = home.new_dir(&wt, "how do I spawn a collider?");
    let second = home.new_dir(&wt, "how do I make it static?");
    fs::create_dir_all(notes.join("design")).unwrap();
    fs::write(notes.join("design/flap.md"), "design\n").unwrap();
    let stem = |d: &Path| d.file_name().unwrap().to_string_lossy().into_owned();
    let to_second = format!("p/t/k/{}", stem(&second));
    let to_first = format!("p/t/k/{}", stem(&first));

    let card = format!(
        r#"{{"verdict": [{{"text": "Spawn it.\nThen read [[{to_second}]]."}}], "see": ["p/t/k/design/flap.md"]}}"#
    );
    let out = home.run(&wt, &["render", first.to_str().unwrap(), "-"], Some(&card));
    assert_eq!(out.code, 0, "{}", out.stderr);
    let card =
        format!(r#"{{"verdict": [{{"text": "Leave out the body."}}], "see": ["{to_first}"]}}"#);
    let out = home.run(&wt, &["render", second.to_str().unwrap(), "-"], Some(&card));
    assert_eq!(out.code, 0, "{}", out.stderr);
    let body = fs::read_to_string(rendered(&first)).unwrap();
    assert!(
        body.contains(&format!("verdict  Spawn it.\n         Then read [[{to_second}]]. [unsourced]\nsee      p/t/k/design/flap.md\n")),
        "{body}"
    );

    let search = home.run(
        &wt,
        &["search", "--links-to", rendered(&second).to_str().unwrap()],
        None,
    );
    assert_eq!(search.code, 0, "{}", search.stderr);
    assert!(search.stdout.contains(&stem(&first)), "{}", search.stdout);
    assert!(!search.stdout.contains(&stem(&second)), "{}", search.stdout);

    let bad = home.run(
        &wt,
        &["render", second.to_str().unwrap(), "-"],
        Some(r#"{"verdict": [{"text": "x"}], "see": ["p/t/k/gone"]}"#),
    );
    assert_eq!(bad.code, 1);
    assert!(
        bad.stderr.contains("render: see[0]: p/t/k/gone not found"),
        "{}",
        bad.stderr
    );

    fs::remove_file(notes.join("design/flap.md")).unwrap();
    let check = home.run(&wt, &["check", rendered(&first).to_str().unwrap()], None);
    assert_eq!(check.code, 1);
    assert!(
        check
            .stderr
            .contains("see[0]: p/t/k/design/flap.md not found"),
        "{}",
        check.stderr
    );
}
