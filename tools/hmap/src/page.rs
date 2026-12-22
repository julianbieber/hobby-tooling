//! One page of a map as read from its markdown: front matter, and blocks whose text
//! carries links to code and to other pages.

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

use crate::diagram::Diagram;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A file of the mapped directory, and the name in it to jump to.
    Code {
        path: String,
        name: Option<String>,
    },
    /// A page of the same map, without its `.md`.
    Page(String),
    Url(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Plain,
    Bold,
    Italic,
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Span {
    pub text: String,
    pub style: Style,
    pub link: Option<Target>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: usize,
        spans: Vec<Span>,
    },
    /// A paragraph, or an item of a list when it has a `marker`, at a nesting `depth`.
    Text {
        depth: usize,
        marker: String,
        spans: Vec<Span>,
    },
    /// Rows of cells; the first row is the header.
    Table(Vec<Vec<Vec<Span>>>),
    Verbatim(Vec<String>),
    /// The error says what keeps the block from being drawn.
    Diagram(Result<Diagram, String>),
    Rule,
}

/// The concept a page goes into: a heading or a diagram box of `page`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expands {
    pub page: String,
    pub concept: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub expands: Option<Expands>,
    /// What was asked for when the page was written; empty when nothing was.
    pub request: String,
    /// The day the page was written, as its front matter states it.
    pub created: Option<String>,
    /// The commit of the mapped code the page was last checked against.
    pub commit: Option<String>,
    pub blocks: Vec<Block>,
    /// Every link with the line it starts on, counted from 1.
    pub links: Vec<(usize, Target)>,
    /// Every diagram that cannot be drawn, with the line that is wrong.
    pub faults: Vec<(usize, String)>,
}

pub fn plain(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

impl Page {
    /// Reads a page. `name` is its title when the front matter gives none.
    pub fn parse(name: &str, source: &str) -> Self {
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_WIKILINKS
            | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
        let mut reader = Reader::default();
        for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
            let before = source.bytes().take(range.start);
            let line = before.filter(|b| *b == b'\n').count() + 1;
            reader.event(event, line);
        }
        let field = |key: &str| {
            reader.meta.lines().find_map(|l| {
                let (k, v) = l.split_once(':')?;
                (k.trim() == key).then(|| unquote(v.trim()))
            })
        };
        Page {
            title: field("title").unwrap_or_else(|| name.to_string()),
            expands: field("expands").and_then(|e| {
                let (page, concept) = e.split_once('#')?;
                Some(Expands {
                    page: page.trim_end_matches(".md").to_string(),
                    concept: concept.to_string(),
                })
            }),
            request: field("request").unwrap_or_default(),
            created: field("created").filter(|c| !c.is_empty()),
            commit: field("commit").filter(|c| !c.is_empty()),
            blocks: reader.blocks,
            links: reader.links,
            faults: reader.faults,
        }
    }

    /// The names a page can be asked to expand: its headings and its diagram boxes.
    pub fn concepts(&self) -> Vec<String> {
        let mut names = Vec::new();
        for block in &self.blocks {
            match block {
                Block::Heading { spans, .. } => names.push(plain(spans)),
                Block::Diagram(Ok(d)) => names.extend(d.nodes.iter().map(|n| n.name.clone())),
                _ => {}
            }
        }
        names
    }
}

fn unquote(value: &str) -> String {
    serde_json::from_str(value).unwrap_or_else(|_| value.trim_matches('\'').to_string())
}

fn target(kind: LinkType, url: &str) -> Target {
    if matches!(kind, LinkType::WikiLink { .. }) {
        return Target::Page(url.trim_end_matches(".md").to_string());
    }
    if url.contains("://") {
        return Target::Url(url.to_string());
    }
    match url.split_once('#') {
        Some((path, name)) => Target::Code {
            path: path.to_string(),
            name: Some(name.to_string()),
        },
        None => Target::Code {
            path: url.to_string(),
            name: None,
        },
    }
}

#[derive(Default)]
struct Reader {
    meta: String,
    in_meta: bool,
    blocks: Vec<Block>,
    links: Vec<(usize, Target)>,
    faults: Vec<(usize, String)>,
    spans: Vec<Span>,
    styles: Vec<Style>,
    link: Option<Target>,
    lists: Vec<Option<u64>>,
    marker: String,
    table: Vec<Vec<Vec<Span>>>,
    fence: Option<(String, usize, String)>,
}

impl Reader {
    fn event(&mut self, event: Event, line: usize) {
        match event {
            Event::Start(tag) => self.start(tag, line),
            Event::End(tag) => self.end(tag),
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                if self.in_meta {
                    self.meta.push_str(&text);
                } else if let Some((_, _, body)) = &mut self.fence {
                    body.push_str(&text);
                } else {
                    let style = self.styles.last().copied().unwrap_or_default();
                    self.push(&text, style);
                }
            }
            Event::Code(text) => self.push(&text, Style::Code),
            Event::SoftBreak | Event::HardBreak => self.push(" ", Style::Plain),
            Event::Rule => self.blocks.push(Block::Rule),
            _ => {}
        }
    }

    fn push(&mut self, text: &str, style: Style) {
        self.spans.push(Span {
            text: text.to_string(),
            style,
            link: self.link.clone(),
        });
    }

    fn start(&mut self, tag: Tag, line: usize) {
        match tag {
            Tag::MetadataBlock(_) => self.in_meta = true,
            Tag::Strong => self.styles.push(Style::Bold),
            Tag::Emphasis => self.styles.push(Style::Italic),
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => {
                let target = target(link_type, &dest_url);
                self.links.push((line, target.clone()));
                self.link = Some(target);
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
            }
            Tag::Item => {
                self.marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}. ");
                        *number += 1;
                        marker
                    }
                    _ => "• ".to_string(),
                };
            }
            Tag::CodeBlock(kind) => {
                let language = match kind {
                    CodeBlockKind::Fenced(language) => language.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.fence = Some((language, line, String::new()));
            }
            Tag::TableHead | Tag::TableRow => self.table.push(Vec::new()),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::MetadataBlock(_) => self.in_meta = false,
            TagEnd::Strong | TagEnd::Emphasis => {
                self.styles.pop();
            }
            TagEnd::Link => self.link = None,
            TagEnd::Paragraph | TagEnd::Item | TagEnd::HtmlBlock => self.flush(),
            TagEnd::List(_) => {
                self.lists.pop();
            }
            TagEnd::Heading(level) => {
                let spans = std::mem::take(&mut self.spans);
                self.blocks.push(Block::Heading {
                    level: heading_level(level),
                    spans,
                });
            }
            TagEnd::CodeBlock => self.end_fence(),
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.spans);
                if let Some(row) = self.table.last_mut() {
                    row.push(cell);
                }
            }
            TagEnd::Table => {
                let table = std::mem::take(&mut self.table);
                self.blocks.push(Block::Table(table));
            }
            _ => {}
        }
    }

    fn end_fence(&mut self) {
        let Some((language, line, body)) = self.fence.take() else {
            return;
        };
        if language != "diagram" {
            let lines = body.lines().map(str::to_string).collect();
            self.blocks.push(Block::Verbatim(lines));
            return;
        }
        let diagram = Diagram::parse(&body).map_err(|(offset, message)| {
            self.faults.push((line + offset, message.clone()));
            message
        });
        self.blocks.push(Block::Diagram(diagram));
    }

    fn flush(&mut self) {
        let spans = std::mem::take(&mut self.spans);
        if spans.is_empty() {
            return;
        }
        self.blocks.push(Block::Text {
            depth: self.lists.len().saturating_sub(1),
            marker: std::mem::take(&mut self.marker),
            spans,
        });
    }
}

fn heading_level(level: pulldown_cmark::HeadingLevel) -> usize {
    use pulldown_cmark::HeadingLevel as L;
    match level {
        L::H1 => 1,
        L::H2 => 2,
        _ => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"---
title: How cities are placed
expands: index.md#Cities
request: "why \"here\"?"
---

## Squares

Each [candidate](src/city.rs#candidate) is **one** spot, see [[roads|the roads]].

- first
- second

```diagram
A | B

A -> C
```
"#;

    #[test]
    fn front_matter_says_what_the_page_expands_and_why() {
        let page = Page::parse("placing", PAGE);
        assert_eq!(page.title, "How cities are placed");
        assert_eq!(page.request, "why \"here\"?");
        let expands = Expands {
            page: "index".to_string(),
            concept: "Cities".to_string(),
        };
        assert_eq!(page.expands, Some(expands));
    }

    #[test]
    fn links_carry_their_target_and_line() {
        let code = Target::Code {
            path: "src/city.rs".to_string(),
            name: Some("candidate".to_string()),
        };
        let links = Page::parse("placing", PAGE).links;
        let expected = vec![(9, code), (9, Target::Page("roads".to_string()))];
        assert_eq!(links, expected);
    }

    #[test]
    fn a_wrong_diagram_names_its_line_in_the_page() {
        let faults = Page::parse("placing", PAGE).faults;
        assert_eq!(faults, vec![(17, "no box is named `C`".to_string())]);
    }

    #[test]
    fn list_items_become_marked_text() {
        let blocks = Page::parse("placing", PAGE).blocks;
        let items = blocks
            .iter()
            .filter(|b| matches!(b, Block::Text { marker, .. } if marker == "• "));
        assert_eq!(items.count(), 2);
    }
}
