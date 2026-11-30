//! What a research file must hold to be rendered, in the shape its question calls for,
//! and the text it renders to. Every claim is either tied to a fetched source or shown as unsourced, and copied
//! text is checked against the source it cites.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const SLOTS: [&str; 4] = ["verdict", "how", "snippet", "breaks"];

pub const PRECEDENT: &str = "precedent";
pub const MATRIX_MIN_OPTIONS: usize = 2;

pub const FIGURE_MIN_LINES: usize = 3;

const LABEL_WIDTH: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Card,
    Matrix,
    Figure,
}

impl Shape {
    pub const ALL: [Shape; 3] = [Shape::Card, Shape::Matrix, Shape::Figure];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Matrix => "matrix",
            Self::Figure => "figure",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shape| shape.as_str() == s)
    }

    /// The shape a question is answered in: a survey of alternatives is a matrix, how a
    /// thing works is a figure, and anything else — a how-to included — is a card.
    pub fn of_question(question: &str) -> Self {
        let q = question
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let any = |res: &[&LazyLock<Option<Regex>>]| {
            res.iter()
                .any(|re| re.as_ref().as_ref().is_some_and(|re| re.is_match(&q)))
        };
        if any(&[&MATRIX_SURVEY, &MATRIX_PHRASE]) {
            Self::Matrix
        } else if any(&[&CARD_HOW_DO, &CARD_HOW_TO]) {
            Self::Card
        } else if any(&[
            &FIGURE_START_VERB,
            &FIGURE_START_ARTICLE,
            &FIGURE_EXPLAIN,
            &FIGURE_WORKS,
        ]) {
            Self::Figure
        } else {
            Self::Card
        }
    }
}

fn re(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

static MATRIX_SURVEY: LazyLock<Option<Regex>> = LazyLock::new(|| {
    re(
        r"\b(which|what)\b.*\b(techniques?|approaches|options|methods|algorithms|alternatives|ways)\b",
    )
});
static MATRIX_PHRASE: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"\b(ways to|alternatives to|approaches to)\b"));
static CARD_HOW_DO: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"\bhow (do|can|should|would) (i|you|we)\b"));
static CARD_HOW_TO: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"\bhow to\b"));
static FIGURE_START_VERB: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"^how (does|do|is|are)\b"));
static FIGURE_START_ARTICLE: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"^how (a|an|the)\b"));
static FIGURE_EXPLAIN: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"^explain how\b"));
static FIGURE_WORKS: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"\bhow .*\bworks?\b"));

/// One entry of a sources dir's `sources.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub id: i64,
    pub url: String,
    #[serde(default)]
    pub fetched: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cached: bool,
}

/// What rendering needs besides the card JSON: the question, the date, the sources
/// and their stored text.
pub struct Context<'a> {
    pub question: &'a str,
    pub date: &'a str,
    pub sources: &'a BTreeMap<i64, String>,
    pub source_text: &'a dyn Fn(i64) -> Result<String, String>,
    /// Whether a link target, from `see` or an inline `[[target]]`, can be linked to.
    pub link_exists: &'a dyn Fn(&str) -> bool,
}

/// A validated research file, ready to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Model {
    Card(CardModel),
    Matrix(MatrixModel),
    Figure(FigureModel),
}

/// A claim of the writer's own: one or more lines, with the source backing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub text: String,
    pub src: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    pub lines: Vec<String>,
    pub src: Option<i64>,
    pub lang: Option<String>,
    /// The link the code was copied from, with its line range when the source is on
    /// GitHub; `None` for code the writer composed.
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    pub quote: String,
    pub src: i64,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardModel {
    pub verdict: Option<Vec<Item>>,
    pub how: Option<Vec<Item>>,
    pub snippet: Option<Snippet>,
    pub breaks: Option<Vec<Quote>>,
    pub see: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Text {
        text: String,
        src: Option<i64>,
    },
    /// The source implementing the option, or `None` when none was found.
    Precedent(Option<i64>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixOption {
    pub name: String,
    pub cells: BTreeMap<String, Cell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixModel {
    pub criteria: Vec<String>,
    pub options: Vec<MatrixOption>,
    pub verdict_option: String,
    pub verdict_text: String,
    pub see: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FigureModel {
    pub lines: Vec<String>,
    pub caption: String,
    pub src: i64,
    pub see: Vec<String>,
}

/// The shape a card JSON names: `card` when it names none, `None` when it names one
/// that does not exist.
pub fn shape_of(card: &Value) -> Option<Shape> {
    match card.get("shape") {
        None => Some(Shape::Card),
        Some(v) => v.as_str().and_then(Shape::parse),
    }
}

/// Checks a card JSON against its shape's rules. The error lists every problem found,
/// each naming the slot, cell or line it is about.
pub fn validate(card: &Value, ctx: &Context<'_>) -> Result<Model, Vec<String>> {
    let mut problems = Vec::new();
    let see = see(card, ctx, &mut problems);
    let model = match shape_of(card) {
        Some(Shape::Card) => validate_card(card, ctx, &mut problems).map(Model::Card),
        Some(Shape::Matrix) => validate_matrix(card, ctx, &mut problems).map(Model::Matrix),
        Some(Shape::Figure) => validate_figure(card, ctx, &mut problems).map(Model::Figure),
        None => {
            problems.push("shape: unknown".into());
            None
        }
    };
    match (model, see) {
        (Some(mut m), Some(see)) if problems.is_empty() => {
            match &mut m {
                Model::Card(c) => c.see = see,
                Model::Matrix(x) => x.see = see,
                Model::Figure(f) => f.see = see,
            }
            Ok(m)
        }
        _ => Err(problems),
    }
}

/// The ids of every source the model cites, ascending.
pub fn cited(model: &Model) -> Vec<i64> {
    let mut ids = std::collections::BTreeSet::new();
    match model {
        Model::Card(c) => {
            for items in [&c.verdict, &c.how].into_iter().flatten() {
                ids.extend(items.iter().filter_map(|i| i.src));
            }
            ids.extend(c.snippet.as_ref().and_then(|s| s.src));
            ids.extend(c.breaks.iter().flatten().map(|q| q.src));
        }
        Model::Matrix(m) => {
            for opt in &m.options {
                for cell in opt.cells.values() {
                    match cell {
                        Cell::Text { src: Some(s), .. } | Cell::Precedent(Some(s)) => {
                            ids.insert(*s);
                        }
                        _ => {}
                    }
                }
            }
        }
        Model::Figure(f) => {
            ids.insert(f.src);
        }
    }
    ids.into_iter().collect()
}

/// Every link target the model holds, its `see` list first and then the inline
/// `[[target]]`s in reading order, each once.
pub fn links(model: &Model) -> Vec<String> {
    let (see, texts): (&[String], Vec<&str>) = match model {
        Model::Card(c) => (
            &c.see,
            [&c.verdict, &c.how]
                .into_iter()
                .flatten()
                .flatten()
                .map(|i| i.text.as_str())
                .collect(),
        ),
        Model::Matrix(m) => (
            &m.see,
            std::iter::once(m.verdict_text.as_str())
                .chain(m.options.iter().flat_map(|o| {
                    o.cells.values().filter_map(|c| match c {
                        Cell::Text { text, .. } => Some(text.as_str()),
                        Cell::Precedent(_) => None,
                    })
                }))
                .collect(),
        ),
        Model::Figure(f) => (&f.see, vec![f.caption.as_str()]),
    };
    let mut out: Vec<String> = Vec::new();
    let inline = texts.into_iter().flat_map(inline_links);
    for target in see.iter().map(String::as_str).chain(inline) {
        if !out.iter().any(|t| t == target) {
            out.push(target.to_string());
        }
    }
    out
}

/// Every link target an unvalidated card JSON holds, as [`links`] finds them in a
/// model, for readers that index cards without rendering them.
pub fn json_links(card: &Value) -> Vec<String> {
    let mut texts = Vec::new();
    json_texts(card, &mut texts);
    let see = card
        .get("see")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    let mut out: Vec<String> = Vec::new();
    for target in see.chain(texts.iter().flat_map(|t| inline_links(t))) {
        if !out.iter().any(|t| t == target) {
            out.push(target.to_string());
        }
    }
    out
}

fn json_texts<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(s) => out.push(s),
        Value::Array(list) => list.iter().for_each(|v| json_texts(v, out)),
        Value::Object(map) => map
            .iter()
            .filter(|(k, _)| !matches!(k.as_str(), "see" | "code" | "quote" | "figure"))
            .for_each(|(_, v)| json_texts(v, out)),
        _ => {}
    }
}

/// The research file's text. `ctx` must be the context `model` was validated against.
pub fn render(model: &Model, ctx: &Context<'_>) -> String {
    match model {
        Model::Card(c) => render_card(c, ctx),
        Model::Matrix(m) => render_matrix(m, ctx),
        Model::Figure(f) => render_figure(f, ctx),
    }
}

/// Whitespace collapsed to single spaces, a non-breaking space included, and trimmed.
pub fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

static INLINE_LINK: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"\[\[([^\[\]\n]+)\]\]"));

fn inline_links(text: &str) -> Vec<&str> {
    INLINE_LINK.as_ref().map_or_else(Vec::new, |re| {
        re.captures_iter(text)
            .filter_map(|c| c.get(1))
            .map(|m| m.as_str())
            .collect()
    })
}

fn single_line(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty() && !s.contains('\n'))
}

fn prose(v: Option<&Value>) -> Option<String> {
    let s = v.and_then(Value::as_str)?;
    let lines: Vec<&str> = s.split('\n').map(str::trim_end).collect();
    let first = lines.iter().position(|l| !l.trim().is_empty())?;
    let last = lines.iter().rposition(|l| !l.trim().is_empty())?;
    Some(lines.get(first..=last)?.join("\n"))
}

fn check_inline(prefix: &str, text: &str, ctx: &Context<'_>, problems: &mut Vec<String>) {
    for target in inline_links(text) {
        if !(ctx.link_exists)(target) {
            problems.push(format!("{prefix}: [[{target}]] not found"));
        }
    }
}

fn see(card: &Value, ctx: &Context<'_>, problems: &mut Vec<String>) -> Option<Vec<String>> {
    let Some(value) = card.get("see") else {
        return Some(Vec::new());
    };
    let Some(list) = value.as_array().filter(|l| !l.is_empty()) else {
        problems.push("see: must be a non-empty list of link targets".into());
        return None;
    };
    let before = problems.len();
    let mut out = Vec::new();
    for (i, v) in list.iter().enumerate() {
        match single_line(Some(v)) {
            None => problems.push(format!("see[{i}]: must be a link target")),
            Some(t) if !(ctx.link_exists)(t) => problems.push(format!("see[{i}]: {t} not found")),
            Some(t) => out.push(t.to_string()),
        }
    }
    (problems.len() == before).then_some(out)
}

fn src_of(v: &Map<String, Value>) -> Option<Option<i64>> {
    match v.get("src") {
        None | Some(Value::Null) => Some(None),
        Some(Value::Number(n)) => n.as_i64().map(Some),
        Some(_) => None,
    }
}

fn validate_card(card: &Value, ctx: &Context<'_>, problems: &mut Vec<String>) -> Option<CardModel> {
    if !SLOTS.iter().any(|s| card.get(*s).is_some()) {
        problems.push(format!(
            "card: no slot filled — give at least one of {}",
            SLOTS.join(", ")
        ));
        return None;
    }
    for slot in SLOTS {
        if card
            .get(slot)
            .and_then(Value::as_object)
            .is_some_and(|o| o.contains_key("empty"))
        {
            problems.push(format!(
                "{slot}: leave the slot out rather than {{\"empty\": …}}"
            ));
        }
    }
    if !problems.is_empty() {
        return None;
    }
    Some(CardModel {
        verdict: card
            .get("verdict")
            .and_then(|v| items("verdict", v, ctx, problems)),
        how: card.get("how").and_then(|v| items("how", v, ctx, problems)),
        snippet: card.get("snippet").and_then(|v| snippet(v, ctx, problems)),
        breaks: card.get("breaks").and_then(|v| breaks(v, ctx, problems)),
        see: Vec::new(),
    })
}

fn items(
    slot: &str,
    value: &Value,
    ctx: &Context<'_>,
    problems: &mut Vec<String>,
) -> Option<Vec<Item>> {
    let Some(list) = value.as_array().filter(|l| !l.is_empty()) else {
        problems.push(format!("{slot}: must be a non-empty list"));
        return None;
    };
    let before = problems.len();
    let mut out = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let Some(text) = item.as_object().and_then(|o| prose(o.get("text"))) else {
            problems.push(format!("{slot}[{i}]: text must be a non-empty string"));
            continue;
        };
        let Some(obj) = item.as_object() else {
            continue;
        };
        check_inline(&format!("{slot}[{i}]"), &text, ctx, problems);
        let src = match src_of(obj) {
            Some(Some(s)) if !ctx.sources.contains_key(&s) => {
                problems.push(format!("{slot}[{i}]: src {s} not in sources.json"));
                None
            }
            Some(s) => s,
            None => {
                problems.push(format!("{slot}[{i}]: src must be a source id"));
                None
            }
        };
        out.push(Item { text, src });
    }
    (problems.len() == before).then_some(out)
}

fn snippet(value: &Value, ctx: &Context<'_>, problems: &mut Vec<String>) -> Option<Snippet> {
    let Some(obj) = value.as_object().filter(|o| o.contains_key("code")) else {
        problems.push("snippet: must be {code, src}, or {code, composed: true}".into());
        return None;
    };
    let Some(code) = obj
        .get("code")
        .and_then(Value::as_str)
        .filter(|c| !c.trim().is_empty())
    else {
        problems.push("snippet: code must be a non-empty string".into());
        return None;
    };
    let lang = match obj.get("lang") {
        None => None,
        Some(v) => match single_line(Some(v)) {
            Some(l) => Some(l.to_string()),
            None => {
                problems.push("snippet: lang must be a non-empty single-line string".into());
                return None;
            }
        },
    };
    let composed = match obj.get("composed") {
        None | Some(Value::Bool(false)) => false,
        Some(Value::Bool(true)) => true,
        Some(_) => {
            problems.push("snippet: composed must be true or false".into());
            return None;
        }
    };
    let code_lines: Vec<&str> = code.trim_end_matches('\n').split('\n').collect();
    let src = src_of(obj).flatten();
    if composed {
        if let Some(s) = src.filter(|s| !ctx.sources.contains_key(s)) {
            problems.push(format!("snippet: src {s} not in sources.json"));
            return None;
        }
        return Some(Snippet {
            lines: dedent(&code_lines),
            src,
            lang,
            link: None,
        });
    }
    let Some((src, url)) = src.and_then(|s| Some((s, ctx.sources.get(&s)?))) else {
        problems
            .push("snippet: src is required and must be in sources.json, unless composed".into());
        return None;
    };
    let text = match (ctx.source_text)(src) {
        Ok(t) => t,
        Err(e) => {
            problems.push(format!("snippet: {e}"));
            return None;
        }
    };
    if !norm(&text).contains(&norm(code)) {
        problems.push(format!(
            "snippet: not verbatim in source [{src}] — copy it, or mark it composed"
        ));
        return None;
    }
    let link = if url.contains("github.com") {
        let Some((a, b)) = line_range(&text, &code_lines) else {
            problems.push(format!(
                "snippet: could not locate a line range in source [{src}]"
            ));
            return None;
        };
        let base = url.split('#').next().unwrap_or(url);
        format!("{base}#L{a}-L{b}")
    } else {
        url.clone()
    };
    Some(Snippet {
        lines: dedent(&code_lines),
        src: Some(src),
        lang,
        link: Some(link),
    })
}

fn line_range(text: &str, code_lines: &[&str]) -> Option<(usize, usize)> {
    let first = code_lines.iter().find(|l| !l.trim().is_empty())?.trim();
    let idx = text.split('\n').position(|l| l.trim() == first)?;
    Some((idx + 1, idx + code_lines.len()))
}

fn dedent(lines: &[&str]) -> Vec<String> {
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                String::new()
            } else {
                l.get(indent..).unwrap_or(l).to_string()
            }
        })
        .collect()
}

fn breaks(value: &Value, ctx: &Context<'_>, problems: &mut Vec<String>) -> Option<Vec<Quote>> {
    let Some(list) = value.as_array().filter(|l| !l.is_empty()) else {
        problems.push("breaks: must be a non-empty list".into());
        return None;
    };
    let before = problems.len();
    let mut out = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let obj = item.as_object();
        let Some(quote) = obj
            .and_then(|o| o.get("quote"))
            .and_then(Value::as_str)
            .filter(|q| !q.trim().is_empty())
        else {
            problems.push(format!("breaks[{i}]: quote must be a non-empty string"));
            continue;
        };
        let Some((src, url)) = obj
            .and_then(src_of)
            .flatten()
            .and_then(|s| Some((s, ctx.sources.get(&s)?)))
        else {
            problems.push(format!(
                "breaks[{i}]: src is required and must be in sources.json"
            ));
            continue;
        };
        match (ctx.source_text)(src) {
            Err(e) => problems.push(format!("breaks[{i}]: {e}")),
            Ok(text) if !norm(&text).contains(&norm(quote)) => {
                problems.push(format!("breaks[{i}]: not verbatim in source [{src}]"));
            }
            Ok(_) => out.push(Quote {
                quote: norm(quote),
                src,
                url: url.clone(),
            }),
        }
    }
    (problems.len() == before).then_some(out)
}

fn ref_tag(src: Option<i64>) -> String {
    src.map_or_else(|| "[unsourced]".to_string(), |s| format!("[{s}]"))
}

fn tagged(text: &str, tag: &str, indent: usize) -> Vec<String> {
    let mut lines: Vec<String> = text
        .split('\n')
        .enumerate()
        .map(|(i, l)| {
            if i == 0 || l.is_empty() {
                l.to_string()
            } else {
                format!("{}{l}", " ".repeat(indent))
            }
        })
        .collect();
    if let Some(last) = lines.last_mut().filter(|_| !tag.is_empty()) {
        last.push(' ');
        last.push_str(tag);
    }
    lines
}

struct Rows {
    lines: Vec<String>,
    width: usize,
}

impl Rows {
    fn new(width: usize) -> Self {
        Self {
            lines: Vec::new(),
            width,
        }
    }

    fn slot(&mut self, label: &str, entries: Vec<Vec<String>>) {
        let labels: Vec<&str> = label.split('\n').collect();
        let body: Vec<String> = entries.into_iter().flatten().collect();
        let n = body.len().max(labels.len());
        for i in 0..n {
            let l = labels.get(i).copied().unwrap_or("");
            let t = body.get(i).map_or("", String::as_str);
            let w = self.width;
            self.lines
                .push(format!("{l:<w$}{t}").trim_end().to_string());
        }
    }
}

fn see_entries(see: &[String]) -> Vec<Vec<String>> {
    see.iter().map(|t| vec![t.clone()]).collect()
}

fn render_card(card: &CardModel, ctx: &Context<'_>) -> String {
    let mut rows = Rows::new(LABEL_WIDTH);
    rows.lines = vec![format!("{}  {}", ctx.question, ctx.date), String::new()];
    if let Some(items) = &card.verdict {
        rows.slot(
            "verdict",
            items
                .iter()
                .map(|i| tagged(&i.text, &ref_tag(i.src), 0))
                .collect(),
        );
    }
    if let Some(items) = &card.how {
        rows.slot(
            "how",
            items
                .iter()
                .enumerate()
                .map(|(n, i)| {
                    let number = format!("{}. ", n + 1);
                    let indent = number.chars().count();
                    let mut lines = tagged(&i.text, &ref_tag(i.src), indent);
                    if let Some(first) = lines.first_mut() {
                        first.insert_str(0, &number);
                    }
                    lines
                })
                .collect(),
        );
    }
    if let Some(s) = &card.snippet {
        let mut entries = s.lines.clone();
        let lang = s
            .lang
            .as_ref()
            .map(|l| format!("{l} · "))
            .unwrap_or_default();
        let origin = s.link.clone().unwrap_or_else(|| "composed".to_string());
        let tag = s.src.map(|k| format!(" [{k}]")).unwrap_or_default();
        entries.push(format!("↳ {lang}{origin}{tag}"));
        rows.slot("snippet", vec![entries]);
    }
    if let Some(quotes) = &card.breaks {
        rows.slot(
            "breaks",
            quotes
                .iter()
                .map(|q| {
                    vec![
                        format!("\"{}\"", q.quote),
                        format!("— {} [{}]", q.url, q.src),
                    ]
                })
                .collect(),
        );
    }
    if !card.see.is_empty() {
        rows.slot("see", see_entries(&card.see));
    }
    let ids = cited(&Model::Card(card.clone()));
    if !ids.is_empty() {
        rows.slot(
            "source",
            ids.iter()
                .filter_map(|i| Some(vec![format!("[{i}] {}", ctx.sources.get(i)?)]))
                .collect(),
        );
    }
    rows.lines.join("\n") + "\n"
}

fn text_cell(
    prefix: &str,
    cell: &Value,
    ctx: &Context<'_>,
    problems: &mut Vec<String>,
) -> Option<Cell> {
    let Some(obj) = cell.as_object() else {
        problems.push(format!("{prefix}: must be an object"));
        return None;
    };
    if obj.keys().any(|k| k != "text" && k != "src") {
        problems.push(format!("{prefix}: unknown keys"));
        return None;
    }
    let Some(text) = prose(obj.get("text")) else {
        problems.push(format!("{prefix}: text must be a non-empty string"));
        return None;
    };
    check_inline(prefix, &text, ctx, problems);
    let src = match src_of(obj) {
        Some(Some(s)) if ctx.sources.contains_key(&s) => Some(s),
        Some(None) => None,
        _ => {
            problems.push(format!(
                "{prefix}: src {} not in sources.json",
                obj.get("src").map(Value::to_string).unwrap_or_default()
            ));
            return None;
        }
    };
    Some(Cell::Text { text, src })
}

fn precedent_cell(
    prefix: &str,
    cell: &Value,
    ctx: &Context<'_>,
    problems: &mut Vec<String>,
) -> Option<Cell> {
    let Some(obj) = cell.as_object() else {
        problems.push(format!("{prefix}: must be an object"));
        return None;
    };
    if obj.contains_key("none") {
        if obj.len() != 1 || obj.get("none") != Some(&Value::Bool(true)) {
            problems.push(format!(
                "{prefix}: a 'none' cell must be exactly {{'none': true}}"
            ));
            return None;
        }
        return Some(Cell::Precedent(None));
    }
    if obj.keys().any(|k| k != "src") {
        problems.push(format!(
            "{prefix}: precedent cell takes only src, or 'none': true"
        ));
        return None;
    }
    match src_of(obj) {
        Some(Some(s)) if ctx.sources.contains_key(&s) => Some(Cell::Precedent(Some(s))),
        _ => {
            problems.push(format!(
                "{prefix}: src is required and must be in sources.json, or 'none': true"
            ));
            None
        }
    }
}

fn criteria(card: &Value, problems: &mut Vec<String>) -> Option<Vec<String>> {
    let Some(list) = card
        .get("criteria")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
    else {
        problems.push("criteria: must be a non-empty list of names".into());
        return None;
    };
    let before = problems.len();
    let mut out = Vec::new();
    for (i, c) in list.iter().enumerate() {
        match prose(Some(c)) {
            Some(name) if name == PRECEDENT || name == "verdict" => {
                problems.push(format!(
                    "criteria[{i}]: '{name}' is a fixed row, not a criterion"
                ));
            }
            Some(name) => out.push(name),
            None => problems.push(format!("criteria[{i}]: must be a non-empty string")),
        }
    }
    if problems.len() != before {
        return None;
    }
    let unique: std::collections::BTreeSet<_> = out.iter().collect();
    if unique.len() != out.len() {
        problems.push("criteria: names must be unique".into());
        return None;
    }
    Some(out)
}

fn validate_matrix(
    card: &Value,
    ctx: &Context<'_>,
    problems: &mut Vec<String>,
) -> Option<MatrixModel> {
    let rows = criteria(card, problems);
    let Some(options) = card
        .get("options")
        .and_then(Value::as_array)
        .filter(|o| o.len() >= MATRIX_MIN_OPTIONS)
    else {
        problems.push(format!(
            "options: must be a list of at least {MATRIX_MIN_OPTIONS} entries"
        ));
        return None;
    };
    let rows = rows?;
    let before = problems.len();
    let mut all_rows = rows.clone();
    all_rows.push(PRECEDENT.to_string());
    let mut parsed = Vec::new();
    for (i, opt) in options.iter().enumerate() {
        let Some(obj) = opt.as_object() else {
            problems.push(format!("options[{i}]: must be an object"));
            continue;
        };
        let name = prose(obj.get("name"));
        if name.is_none() {
            problems.push(format!("options[{i}].name: must be a non-empty string"));
        }
        let empty = Map::new();
        let cells = match obj.get("cells").and_then(Value::as_object) {
            Some(c) => c,
            None => {
                problems.push(format!("options[{i}].cells: must be an object"));
                &empty
            }
        };
        let extra: Vec<&String> = cells.keys().filter(|k| !all_rows.contains(k)).collect();
        let missing: Vec<&String> = all_rows
            .iter()
            .filter(|r| !cells.contains_key(*r))
            .collect();
        if !extra.is_empty() {
            problems.push(format!("options[{i}].cells: unknown criteria {extra:?}"));
        }
        if !missing.is_empty() {
            problems.push(format!("options[{i}].cells: missing criteria {missing:?}"));
        }
        let mut parsed_cells = BTreeMap::new();
        for crit in &all_rows {
            let Some(cell) = cells.get(crit) else {
                continue;
            };
            let prefix = format!("options[{i}].cells.{crit}");
            let c = if crit == PRECEDENT {
                precedent_cell(&prefix, cell, ctx, problems)
            } else {
                text_cell(&prefix, cell, ctx, problems)
            };
            if let Some(c) = c {
                parsed_cells.insert(crit.clone(), c);
            }
        }
        if let Some(name) = name {
            parsed.push(MatrixOption {
                name,
                cells: parsed_cells,
            });
        }
    }
    let names: std::collections::BTreeSet<&str> = parsed.iter().map(|o| o.name.as_str()).collect();
    if names.len() != parsed.len() {
        problems.push("options: names must be unique".into());
    }
    let verdict = card.get("verdict").and_then(Value::as_object);
    let mut verdict_parts = None;
    match verdict {
        None => problems.push("verdict: must be an object with option and text".into()),
        Some(v) => {
            let option = v
                .get("option")
                .and_then(Value::as_str)
                .filter(|o| names.contains(o));
            if option.is_none() {
                problems.push("verdict.option: must name exactly one option".into());
            }
            match prose(v.get("text")) {
                None => problems.push("verdict.text: must be a non-empty string".into()),
                Some(t) => {
                    check_inline("verdict.text", &t, ctx, problems);
                    verdict_parts = option.map(|o| (o.to_string(), t));
                }
            }
        }
    }
    if problems.len() != before {
        return None;
    }
    let (verdict_option, verdict_text) = verdict_parts?;
    Some(MatrixModel {
        criteria: rows,
        options: parsed,
        verdict_option,
        verdict_text,
        see: Vec::new(),
    })
}

fn cell_text(crit: &str, opt: &MatrixOption, indent: usize) -> Vec<String> {
    match opt.cells.get(crit) {
        Some(Cell::Precedent(None)) => vec!["none found".into()],
        Some(Cell::Precedent(Some(s))) => vec![format!("[{s}]")],
        Some(Cell::Text { text, src }) => tagged(
            text,
            &src.map(|s| format!("[{s}]")).unwrap_or_default(),
            indent,
        ),
        None => Vec::new(),
    }
}

fn render_matrix(m: &MatrixModel, ctx: &Context<'_>) -> String {
    let labels: Vec<&str> = m
        .criteria
        .iter()
        .map(String::as_str)
        .chain([PRECEDENT])
        .collect();
    let width = labels
        .iter()
        .flat_map(|l| l.split('\n'))
        .map(|l| l.chars().count())
        .chain([LABEL_WIDTH - 2, "verdict".len()])
        .max()
        .unwrap_or(0)
        + 2;
    let mut rows = Rows::new(width);
    rows.lines = vec![format!("question: {}", ctx.question), String::new()];
    let name_line = m.verdict_option.split('\n').next().unwrap_or("");
    let verdict = format!("{name_line} — {}", m.verdict_text);
    rows.slot("verdict", vec![tagged(&verdict, "", 0)]);
    for opt in &m.options {
        rows.lines.push(String::new());
        for (i, line) in opt.name.split('\n').enumerate() {
            rows.lines.push(if i == 0 {
                format!("── {line} ──")
            } else {
                format!("   {line}")
            });
        }
        for label in &labels {
            rows.slot(label, vec![cell_text(label, opt, 0)]);
        }
    }
    if !m.see.is_empty() {
        rows.lines.push(String::new());
        rows.slot("see", see_entries(&m.see));
    }
    rows.lines.push(String::new());
    for i in cited(&Model::Matrix(m.clone())) {
        if let Some(url) = ctx.sources.get(&i) {
            rows.lines.push(format!("[{i}] {url}"));
        }
    }
    rows.lines.join("\n") + "\n"
}

fn is_drawing(c: char) -> bool {
    "|+/\\<>^=#".contains(c)
        || matches!(u32::from(c), 0x2500..=0x257F | 0x2190..=0x21FF | 0x2580..=0x259F | 0x25A0..=0x25FF)
}

fn validate_figure(
    card: &Value,
    ctx: &Context<'_>,
    problems: &mut Vec<String>,
) -> Option<FigureModel> {
    let mut lines: Vec<String> = match card.get("figure") {
        Some(Value::Array(list)) => {
            let strs: Option<Vec<String>> = list
                .iter()
                .map(|l| l.as_str().map(|s| s.trim_end().to_string()))
                .collect();
            let Some(strs) = strs else {
                problems.push("figure: list entries must be strings".into());
                return None;
            };
            strs
        }
        Some(Value::String(s)) => s.split('\n').map(|l| l.trim_end().to_string()).collect(),
        _ => {
            problems.push("figure: must be a string or a list of strings".into());
            return None;
        }
    };
    while lines.first().is_some_and(String::is_empty) {
        lines.remove(0);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let before = problems.len();
    if lines.len() < FIGURE_MIN_LINES {
        problems.push(format!(
            "figure: must have at least {FIGURE_MIN_LINES} lines, has {}",
            lines.len()
        ));
    }
    for (n, line) in lines.iter().enumerate() {
        if line.contains('\t') {
            problems.push(format!("figure: line {}: contains a tab", n + 1));
        }
    }
    if !lines.iter().any(|l| l.chars().any(is_drawing)) {
        problems
            .push("figure: no drawing character found — a figure of words only is prose".into());
    }
    let caption = card
        .get("caption")
        .and_then(Value::as_object)
        .filter(|c| c.len() == 2 && c.contains_key("text") && c.contains_key("src"));
    let mut parsed = None;
    match caption {
        None => problems.push("caption: must be exactly {text, src}".into()),
        Some(c) => {
            let text = prose(c.get("text"));
            match &text {
                None => problems.push("caption: text must be a non-empty string".into()),
                Some(t) => check_inline("caption", t, ctx, problems),
            }
            let src = src_of(c).flatten().filter(|s| ctx.sources.contains_key(s));
            if src.is_none() {
                problems.push("caption: src is required and must be in sources.json".into());
            }
            parsed = text.zip(src);
        }
    }
    if problems.len() != before {
        return None;
    }
    let (caption, src) = parsed?;
    Some(FigureModel {
        lines,
        caption,
        src,
        see: Vec::new(),
    })
}

fn render_figure(f: &FigureModel, ctx: &Context<'_>) -> String {
    let mut body = vec![format!("question: {}", ctx.question), String::new()];
    body.extend(f.lines.iter().map(|l| {
        if l.is_empty() {
            String::new()
        } else {
            format!("    {l}")
        }
    }));
    body.extend(
        tagged(&f.caption, &format!("[{}]", f.src), 0)
            .into_iter()
            .map(|l| if l.is_empty() { l } else { format!("    {l}") }),
    );
    if !f.see.is_empty() {
        body.push(String::new());
        let mut rows = Rows::new(LABEL_WIDTH);
        rows.slot("see", see_entries(&f.see));
        body.extend(rows.lines);
    }
    body.push(String::new());
    body.push(format!(
        "[{}] {}",
        f.src,
        ctx.sources.get(&f.src).cloned().unwrap_or_default()
    ));
    body.join("\n") + "\n"
}

#[cfg(test)]
mod tests;
