//! Diagrams of a map page: boxes a page places in rows, and labelled arrows between
//! them, drawn as text that fits a given width.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub note: String,
    pub hot: bool,
    /// A character drawn in front of the name.
    pub sign: Option<char>,
    row: usize,
    col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Arrow {
    from: usize,
    to: usize,
    label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagram {
    pub caption: String,
    pub nodes: Vec<Node>,
    arrows: Vec<Arrow>,
}

/// What a drawn character belongs to. Numbers are indices into `Diagram::nodes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Blank,
    Border(usize),
    Name(usize),
    Note(usize),
    Line { from: usize, to: usize },
    Label { from: usize, to: usize },
}

pub type Glyph = (char, Part);

/// A drawn diagram. `boxes` holds each node's rectangle, in the order of
/// `Diagram::nodes`.
#[derive(Debug, Clone, Default)]
pub struct Picture {
    pub rows: Vec<Vec<Glyph>>,
    pub boxes: Vec<Area>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Area {
    fn center(&self) -> (usize, usize) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

impl Diagram {
    /// Reads the body of a `diagram` block. The error names the line that is wrong,
    /// counted from 1 within the block.
    pub fn parse(source: &str) -> Result<Self, (usize, String)> {
        let mut diagram = Diagram {
            caption: String::new(),
            nodes: Vec::new(),
            arrows: Vec::new(),
        };
        let mut row = 0;
        let mut in_arrows = false;
        for (number, line) in source.lines().enumerate().map(|(i, l)| (i + 1, l.trim())) {
            if line.is_empty() {
                in_arrows = !diagram.nodes.is_empty();
            } else if in_arrows {
                let arrow = diagram.parse_arrow(line).map_err(|e| (number, e))?;
                diagram.arrows.push(arrow);
            } else if let Some(caption) = line.strip_prefix("caption:") {
                diagram.caption = caption.trim().to_string();
            } else {
                diagram.parse_row(line, row).map_err(|e| (number, e))?;
                row += 1;
            }
        }
        if diagram.nodes.is_empty() {
            return Err((1, "the diagram has no boxes".to_string()));
        }
        Ok(diagram)
    }

    fn parse_row(&mut self, line: &str, row: usize) -> Result<(), String> {
        for (col, cell) in line.split('|').map(str::trim).enumerate() {
            if cell == "-" || cell.is_empty() {
                continue;
            }
            let (hot, cell) = match cell.strip_prefix('*') {
                Some(rest) => (true, rest.trim()),
                None => (false, cell),
            };
            let (name, note) = cell.split_once(':').unwrap_or((cell, ""));
            let name = name.trim().to_string();
            if self.nodes.iter().any(|n| n.name == name) {
                return Err(format!("the box `{name}` is there twice"));
            }
            self.nodes.push(Node {
                name,
                note: note.trim().to_string(),
                hot,
                sign: None,
                row,
                col,
            });
        }
        Ok(())
    }

    fn parse_arrow(&self, line: &str) -> Result<Arrow, String> {
        let (from, rest) = line
            .split_once("->")
            .ok_or_else(|| format!("`{line}` is not an arrow `A -> B: label`"))?;
        let (to, label) = rest.split_once(':').unwrap_or((rest, ""));
        let find = |name: &str| {
            self.nodes
                .iter()
                .position(|n| n.name == name.trim())
                .ok_or_else(|| format!("no box is named `{}`", name.trim()))
        };
        let (from, to) = (find(from)?, find(to)?);
        if from == to {
            return Err(format!("`{line}` points a box at itself"));
        }
        Ok(Arrow {
            from,
            to,
            label: label.trim().to_string(),
        })
    }

    /// Draws the diagram at most `width` characters wide. Where the rows as written do
    /// not fit, they are drawn as columns; where that does not fit either, the boxes
    /// and arrows are listed. A label with no room beside its arrow becomes a number,
    /// explained below the drawing.
    pub fn draw(&self, width: usize) -> Picture {
        let mut best: Option<(usize, Canvas)> = None;
        for turned in [false, true] {
            for inner in [24, 18, 14, 11] {
                for gap in [3, 4, 5, 7] {
                    let Some(canvas) = self.attempt(width, turned, inner, gap) else {
                        continue;
                    };
                    let misses = canvas.unplaced.len();
                    if misses == 0 {
                        return canvas.finish(self);
                    }
                    if best.as_ref().is_none_or(|(least, _)| misses < *least) {
                        best = Some((misses, canvas));
                    }
                }
            }
        }
        match best {
            Some((_, canvas)) => canvas.finish(self),
            None => self.list(width),
        }
    }

    fn attempt(&self, width: usize, turned: bool, inner: usize, gap: usize) -> Option<Canvas> {
        let boxes = self.place(width, turned, inner, gap)?;
        let height = boxes.iter().map(|b| b.y + b.h).max()? + MARGIN_Y;
        let mut canvas = Canvas::new(width, height, boxes);
        canvas.draw_boxes(self, inner);
        let mut order: Vec<usize> = (0..self.arrows.len()).collect();
        order.sort_by_key(|i| self.arrows.get(*i).map(|a| canvas.distance(a)));
        let mut paths = Vec::new();
        for index in order {
            let arrow = self.arrows.get(index)?;
            let path = canvas.route(arrow)?;
            canvas.draw_path(arrow, &path);
            paths.push((index, path));
        }
        paths.sort_by_key(|(index, _)| *index);
        for (index, path) in paths {
            let arrow = self.arrows.get(index)?;
            if !arrow.label.is_empty() && !canvas.label(arrow, &path) {
                canvas.unplaced.push((index, path));
            }
        }
        Some(canvas)
    }

    fn place(&self, width: usize, turned: bool, inner: usize, gap: usize) -> Option<Vec<Area>> {
        let at = |n: &Node| {
            if turned {
                (n.col, n.row)
            } else {
                (n.row, n.col)
            }
        };
        let rows = self.nodes.iter().map(|n| at(n).0).max()? + 1;
        let cols = self.nodes.iter().map(|n| at(n).1).max()? + 1;
        let mut widths = vec![0; cols];
        let mut heights = vec![0; rows];
        for node in &self.nodes {
            let lines = node.lines(inner);
            let widest = lines.iter().map(|(l, _)| count(l)).max().unwrap_or(0);
            let (row, col) = at(node);
            if let Some(w) = widths.get_mut(col) {
                *w = widest.max(*w).max(6);
            }
            if let Some(h) = heights.get_mut(row) {
                *h = lines.len().max(*h);
            }
        }
        let boxes_wide: usize = widths.iter().map(|w| w + 4).sum();
        let between = |right: usize| {
            self.arrows.iter().filter(move |a| {
                let ends = [a.from, a.to].map(|i| self.nodes.get(i).map(at));
                matches!(ends, [Some((r1, c1)), Some((r2, c2))]
                    if r1 == r2 && c1.max(c2) == right && c1.min(c2) + 1 == right)
            })
        };
        let least: Vec<usize> = (1..cols)
            .map(|right| {
                let word = between(right).map(|a| longest_word(&a.label)).max();
                (word.unwrap_or(0) + 2).max(4)
            })
            .collect();
        let spare: Vec<usize> = (1..cols)
            .zip(&least)
            .map(|(right, least)| {
                let label = between(right).map(|a| count(&a.label).min(24)).max();
                (label.unwrap_or(0) + 4).max(6).saturating_sub(*least)
            })
            .collect();
        let room = width
            .checked_sub(boxes_wide + 2 * MARGIN_X)?
            .checked_sub(least.iter().sum())?;
        let wanted: usize = spare.iter().sum();
        let gaps = least
            .iter()
            .zip(&spare)
            .map(|(least, spare)| least + spare * room.min(wanted) / wanted.max(1));
        let mut xs = vec![MARGIN_X];
        for (w, g) in widths.iter().zip(gaps) {
            xs.push(xs.last()? + w + 4 + g);
        }
        let mut ys = vec![MARGIN_Y];
        for h in &heights {
            ys.push(ys.last()? + h + 2 + gap);
        }
        self.nodes
            .iter()
            .map(|node| {
                let (row, col) = at(node);
                Some(Area {
                    x: *xs.get(col)?,
                    y: *ys.get(row)?,
                    w: widths.get(col)? + 4,
                    h: heights.get(row)? + 2,
                })
            })
            .collect()
    }

    fn list(&self, width: usize) -> Picture {
        let mut picture = Picture::default();
        for (i, node) in self.nodes.iter().enumerate() {
            let y = picture.rows.len();
            let mut row = glyphs(&node.signed(), Part::Name(i));
            if !node.note.is_empty() {
                row.extend(glyphs(&format!("  {}", node.note), Part::Note(i)));
            }
            row.truncate(width);
            picture.boxes.push(Area {
                x: 0,
                y,
                w: row.len(),
                h: 1,
            });
            picture.rows.push(row);
            for arrow in self.arrows.iter().filter(|a| a.from == i) {
                let (from, to) = (arrow.from, arrow.to);
                let target = self.nodes.get(to).map_or("", |n| n.name.as_str());
                let mut row = glyphs(&format!("  ─▶ {target}"), Part::Line { from, to });
                if !arrow.label.is_empty() {
                    let label = format!(": {}", arrow.label);
                    row.extend(glyphs(&label, Part::Label { from, to }));
                }
                row.truncate(width);
                picture.rows.push(row);
            }
        }
        picture
    }
}

impl Node {
    fn signed(&self) -> String {
        match self.sign {
            Some(sign) => format!("{sign} {}", self.name),
            None => self.name.clone(),
        }
    }

    fn lines(&self, width: usize) -> Vec<(String, bool)> {
        let name = wrap(&self.signed(), width).into_iter().map(|l| (l, true));
        let note = wrap(&self.note, width).into_iter().map(|l| (l, false));
        name.chain(note).collect()
    }
}

/// Breaks `text` at spaces into lines of at most `width` characters; a longer word is
/// cut.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let mut word: Vec<char> = word.chars().collect();
        while !word.is_empty() {
            let rest = word.split_off(word.len().min(width.max(1)));
            let piece: String = word.iter().collect();
            match lines.last_mut() {
                Some(line) if count(line) + 1 + word.len() <= width => {
                    line.push(' ');
                    line.push_str(&piece);
                }
                _ => lines.push(piece),
            }
            word = rest;
        }
    }
    lines
}

fn longest_word(text: &str) -> usize {
    text.split_whitespace().map(count).max().unwrap_or(0)
}

fn count(text: &str) -> usize {
    text.chars().count()
}

fn glyphs(text: &str, part: Part) -> Vec<Glyph> {
    text.chars().map(|c| (c, part)).collect()
}

const MARGIN_X: usize = 3;
const MARGIN_Y: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Dir {
    Up,
    Right,
    Down,
    Left,
}

const DIRS: [Dir; 4] = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];

impl Dir {
    fn index(self) -> usize {
        match self {
            Dir::Up => 0,
            Dir::Right => 1,
            Dir::Down => 2,
            Dir::Left => 3,
        }
    }

    fn back(self) -> Self {
        match self {
            Dir::Up => Dir::Down,
            Dir::Right => Dir::Left,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
        }
    }

    fn vertical(self) -> bool {
        matches!(self, Dir::Up | Dir::Down)
    }

    fn step(self, (x, y): (usize, usize)) -> Option<(usize, usize)> {
        match self {
            Dir::Up => Some((x, y.checked_sub(1)?)),
            Dir::Right => Some((x + 1, y)),
            Dir::Down => Some((x, y + 1)),
            Dir::Left => Some((x.checked_sub(1)?, y)),
        }
    }

    fn head(self) -> char {
        match self {
            Dir::Up => '▲',
            Dir::Right => '▶',
            Dir::Down => '▼',
            Dir::Left => '◀',
        }
    }
}

fn line_char(a: Dir, b: Dir) -> char {
    let has = |d| a == d || b == d;
    match (
        has(Dir::Up),
        has(Dir::Right),
        has(Dir::Down),
        has(Dir::Left),
    ) {
        (true, true, _, _) => '╰',
        (true, _, _, true) => '╯',
        (_, true, true, _) => '╭',
        (_, _, true, true) => '╮',
        (true, _, _, _) | (_, _, true, _) => '│',
        _ => '─',
    }
}

type Step = ((usize, usize), Dir);

struct Canvas {
    width: usize,
    height: usize,
    cells: Vec<Glyph>,
    boxes: Vec<Area>,
    unplaced: Vec<(usize, Vec<Step>)>,
}

impl Canvas {
    fn new(width: usize, height: usize, boxes: Vec<Area>) -> Self {
        Canvas {
            width,
            height,
            cells: vec![(' ', Part::Blank); width * height],
            boxes,
            unplaced: Vec::new(),
        }
    }

    fn get(&self, (x, y): (usize, usize)) -> Option<Glyph> {
        if x >= self.width {
            return None;
        }
        self.cells.get(y * self.width + x).copied()
    }

    fn put(&mut self, (x, y): (usize, usize), glyph: Glyph) {
        if x < self.width
            && let Some(cell) = self.cells.get_mut(y * self.width + x)
        {
            *cell = glyph;
        }
    }

    fn write(&mut self, (x, y): (usize, usize), text: &str, part: Part) {
        for (i, c) in text.chars().enumerate() {
            self.put((x + i, y), (c, part));
        }
    }

    fn draw_boxes(&mut self, diagram: &Diagram, inner: usize) {
        for (i, (node, area)) in diagram.nodes.iter().zip(self.boxes.clone()).enumerate() {
            let [tl, tr, bl, br, h, v] = if node.hot {
                ['┏', '┓', '┗', '┛', '━', '┃']
            } else {
                ['┌', '┐', '└', '┘', '─', '│']
            };
            let border = Part::Border(i);
            let bar: String = std::iter::repeat_n(h, area.w - 2).collect();
            let (right, bottom) = (area.x + area.w - 1, area.y + area.h - 1);
            self.write((area.x, area.y), &format!("{tl}{bar}{tr}"), border);
            self.write((area.x, bottom), &format!("{bl}{bar}{br}"), border);
            for y in area.y + 1..bottom {
                self.put((area.x, y), (v, border));
                self.put((right, y), (v, border));
                for x in area.x + 1..right {
                    self.put((x, y), (' ', border));
                }
            }
            for (y, (line, is_name)) in (area.y + 1..).zip(node.lines(inner)) {
                let part = if is_name {
                    Part::Name(i)
                } else {
                    Part::Note(i)
                };
                self.write((area.x + 2, y), &line, part);
            }
        }
    }

    fn distance(&self, arrow: &Arrow) -> usize {
        let center = |i: usize| self.boxes.get(i).map(Area::center).unwrap_or_default();
        let ((ax, ay), (bx, by)) = (center(arrow.from), center(arrow.to));
        ax.abs_diff(bx) + 2 * ay.abs_diff(by)
    }

    fn ports(&self, area: Area) -> Vec<(Step, usize)> {
        let (cx, cy) = area.center();
        let mut ports = Vec::new();
        for x in area.x + 2..(area.x + area.w).saturating_sub(2) {
            let cost = x.abs_diff(cx);
            if let Some(above) = area.y.checked_sub(1) {
                ports.push((((x, above), Dir::Up), cost));
            }
            ports.push((((x, area.y + area.h), Dir::Down), cost));
        }
        for y in area.y + 1..(area.y + area.h).saturating_sub(1) {
            let cost = 2 * y.abs_diff(cy);
            if let Some(left) = area.x.checked_sub(1) {
                ports.push((((left, y), Dir::Left), cost));
            }
            ports.push((((area.x + area.w, y), Dir::Right), cost));
        }
        ports
    }

    fn entry_cost(&self, at: (usize, usize), dir: Dir) -> Option<usize> {
        let (c, part) = self.get(at)?;
        let crossing = match part {
            Part::Blank => 0,
            Part::Line { .. } if c == '│' && !dir.vertical() => 14,
            Part::Line { .. } if c == '─' && dir.vertical() => 14,
            _ => return None,
        };
        let beside = DIRS
            .into_iter()
            .filter(|d| d.vertical() != dir.vertical())
            .filter_map(|d| self.get(d.step(at)?))
            .map(|(_, part)| match part {
                Part::Blank => 0,
                _ => 3,
            })
            .sum::<usize>();
        Some(1 + crossing + beside)
    }

    fn route(&self, arrow: &Arrow) -> Option<Vec<Step>> {
        const TURN: usize = 6;
        let from = *self.boxes.get(arrow.from)?;
        let to = *self.boxes.get(arrow.to)?;
        let states = self.width * self.height * 4;
        let index = |((x, y), dir): Step| (y * self.width + x) * 4 + dir.index();
        let mut cost = vec![usize::MAX; states];
        let mut came: Vec<Option<Step>> = vec![None; states];
        let mut goals = vec![None; states];
        for ((at, side), extra) in self.ports(to) {
            if let Some(goal) = goals.get_mut(index((at, side.back()))) {
                *goal = Some(extra);
            }
        }
        let mut heap = BinaryHeap::new();
        for (step, extra) in self.ports(from) {
            if self.get(step.0).is_none_or(|(_, p)| p != Part::Blank) {
                continue;
            }
            let Some(entry) = self.entry_cost(step.0, step.1) else {
                continue;
            };
            if let Some(known) = cost.get_mut(index(step)) {
                *known = entry + extra;
                heap.push(Reverse((entry + extra, step, false)));
            }
        }
        while let Some(Reverse((spent, step, arrived))) = heap.pop() {
            if arrived {
                let mut path = vec![step];
                let mut at = step;
                while let Some(before) = came.get(index(at)).copied().flatten() {
                    path.push(before);
                    at = before;
                }
                path.reverse();
                return Some(path);
            }
            if cost.get(index(step)).is_none_or(|known| spent > *known) {
                continue;
            }
            let (at, dir) = step;
            let open = self.get(at).is_some_and(|(_, p)| p == Part::Blank);
            if open && let Some(extra) = goals.get(index(step)).copied().flatten() {
                heap.push(Reverse((spent + extra, step, true)));
            }
            for next_dir in DIRS {
                if next_dir == dir.back() || (next_dir != dir && !open) {
                    continue;
                }
                let Some(next) = next_dir.step(at) else {
                    continue;
                };
                let Some(entry) = self.entry_cost(next, next_dir) else {
                    continue;
                };
                let turn = if next_dir == dir { 0 } else { TURN };
                let total = spent + entry + turn;
                let slot = index((next, next_dir));
                if let Some(known) = cost.get_mut(slot)
                    && total < *known
                {
                    *known = total;
                    if let Some(before) = came.get_mut(slot) {
                        *before = Some(step);
                    }
                    heap.push(Reverse((total, (next, next_dir), false)));
                }
            }
        }
        None
    }

    fn draw_path(&mut self, arrow: &Arrow, path: &[Step]) {
        let part = Part::Line {
            from: arrow.from,
            to: arrow.to,
        };
        let next = path.iter().skip(1).map(|(_, d)| Some(*d)).chain([None]);
        for ((at, dir), out) in path.iter().zip(next) {
            let glyph = match out {
                None => dir.head(),
                Some(_) if self.get(*at).is_some_and(|(_, p)| p != Part::Blank) => '┼',
                Some(out) => line_char(dir.back(), out),
            };
            self.put(*at, (glyph, part));
        }
    }

    fn label(&mut self, arrow: &Arrow, path: &[Step]) -> bool {
        let own = Part::Line {
            from: arrow.from,
            to: arrow.to,
        };
        let length = count(&arrow.label);
        let mut best: Option<(usize, usize, usize, Vec<String>)> = None;
        let mut seen = 0;
        for lines in 1..=4 {
            let Some(text) = (length.div_ceil(lines).max(longest_word(&arrow.label))..=length)
                .map(|w| wrap(&arrow.label, w))
                .find(|t| t.len() <= lines)
            else {
                continue;
            };
            if text.len() == seen {
                continue;
            }
            seen = text.len();
            let w = text.iter().map(|l| count(l)).max().unwrap_or(0);
            let h = text.len();
            for (offset, ((x, y), dir)) in path.iter().enumerate() {
                let off_middle = offset.abs_diff(path.len() / 2);
                let spots = if dir.vertical() {
                    let top = y.checked_sub(h / 2);
                    [
                        top.map(|t| (x + 2, t, 0)),
                        top.and_then(|t| Some((x.checked_sub(w + 1)?, t, 0))),
                    ]
                } else {
                    let left = x.checked_sub(w / 2);
                    [
                        left.and_then(|l| Some((l, y.checked_sub(h)?, 0))),
                        left.map(|l| (l, y + 1, 2)),
                    ]
                };
                for (lx, ly, side) in spots.into_iter().flatten() {
                    let Some(crowding) = self.crowding(lx, ly, w, h, own) else {
                        continue;
                    };
                    let cost = 4 * h + off_middle + side + crowding;
                    if best.as_ref().is_none_or(|(least, ..)| cost < *least) {
                        best = Some((cost, lx, ly, text.clone()));
                    }
                }
            }
        }
        let Some((_, x, y, text)) = best else {
            return false;
        };
        let part = Part::Label {
            from: arrow.from,
            to: arrow.to,
        };
        for (line_y, line) in (y..).zip(&text) {
            self.write((x, line_y), line, part);
        }
        true
    }

    fn crowding(&self, x: usize, y: usize, w: usize, h: usize, own: Part) -> Option<usize> {
        let mut crowding = 0;
        for cy in y..y + h {
            for cx in x..x + w {
                if self.get((cx, cy))?.1 != Part::Blank {
                    return None;
                }
            }
            for cx in [x.checked_sub(1)?, x + w] {
                if self.get((cx, cy))?.1 != Part::Blank {
                    return None;
                }
            }
        }
        for cx in x..x + w {
            for cy in [y.checked_sub(1), Some(y + h)].into_iter().flatten() {
                if let Some((_, Part::Line { from, to })) = self.get((cx, cy))
                    && own != (Part::Line { from, to })
                {
                    crowding += 4;
                }
            }
        }
        Some(crowding)
    }

    fn finish(mut self, diagram: &Diagram) -> Picture {
        let mut legend = Vec::new();
        for (number, (index, path)) in (0x2460..).zip(std::mem::take(&mut self.unplaced)) {
            let Some(arrow) = diagram.arrows.get(index) else {
                continue;
            };
            let part = Part::Label {
                from: arrow.from,
                to: arrow.to,
            };
            let mark = char::from_u32(number).unwrap_or('*');
            if let Some((at, _)) = path.get(path.len() / 2) {
                self.put(*at, (mark, part));
            }
            for (i, line) in wrap(&arrow.label, self.width.saturating_sub(2))
                .into_iter()
                .enumerate()
            {
                let lead = if i == 0 { mark } else { ' ' };
                legend.push(glyphs(&format!("{lead} {line}"), part));
            }
        }
        let blank = |row: &[Glyph]| row.iter().all(|(_, p)| *p == Part::Blank);
        let mut rows: Vec<Vec<Glyph>> = self
            .cells
            .chunks(self.width.max(1))
            .map(<[Glyph]>::to_vec)
            .collect();
        while rows.last().is_some_and(|r| blank(r)) {
            rows.pop();
        }
        let top = rows.iter().take_while(|r| blank(r)).count();
        rows.drain(..top);
        let left = rows
            .iter()
            .map(|r| r.iter().take_while(|(_, p)| *p == Part::Blank).count())
            .min()
            .unwrap_or(0);
        for row in &mut rows {
            row.drain(..left.min(row.len()));
            while row.last().is_some_and(|(_, p)| *p == Part::Blank) {
                row.pop();
            }
        }
        let boxes = self
            .boxes
            .iter()
            .map(|b| Area {
                x: b.x - left,
                y: b.y - top,
                ..*b
            })
            .collect();
        if !legend.is_empty() {
            rows.push(Vec::new());
            rows.append(&mut legend);
        }
        Picture { rows, boxes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CITY: &str = "\
caption: A city grows until its land stops keeping up.
Land: fields, woods, seams | *Stores: six resources | People: eat, use goods, build
- | Traders: buy cheap, sell dear | -

Land -> Stores: workers (food: × rain)
Stores -> People: food, goods
Stores -> Traders: surplus
Traders -> Stores: shortage
People -> Land: more people claim more fields, and spend wood and stone on town tiles";

    fn text(picture: &Picture) -> String {
        let row = |r: &Vec<Glyph>| r.iter().map(|(c, _)| *c).collect::<String>();
        picture.rows.iter().map(row).collect::<Vec<_>>().join("\n")
    }

    fn drawn(source: &str, width: usize) -> Picture {
        Diagram::parse(source).map_or_else(|_| Picture::default(), |d| d.draw(width))
    }

    #[test]
    fn every_label_and_box_is_readable_at_common_widths() {
        for width in [60, 80, 100, 140, 200] {
            let picture = drawn(CITY, width);
            let all = text(&picture);
            for word in ["Land", "Stores", "Traders", "People", "surplus", "shortage"] {
                assert!(all.contains(word), "{word} missing at {width}:\n{all}");
            }
            assert!(picture.rows.iter().all(|r| r.len() <= width));
            assert_eq!(all.matches(['▶', '◀', '▲', '▼']).count(), 5, "{all}");
        }
    }

    #[test]
    fn a_row_too_wide_for_the_screen_is_drawn_as_a_column() {
        let source =
            "A: one | B: two | C: three | D: four | E: five\n\nA -> B\nB -> C\nC -> D\nD -> E";
        let picture = drawn(source, 40);
        let ys: Vec<usize> = picture.boxes.iter().map(|b| b.y).collect();
        assert!(ys.is_sorted_by(|a, b| a < b), "{}", text(&picture));
    }

    #[test]
    fn a_diagram_that_fits_no_way_is_listed() {
        let picture = drawn("Terrain | World\n\nTerrain -> World: makes", 14);
        assert_eq!(text(&picture), "Terrain\n  ─▶ World: ma\nWorld");
    }

    #[test]
    fn mistakes_name_their_line() {
        let error = |s: &str| Diagram::parse(s).err().map(|(line, _)| line);
        assert_eq!(error("A | B\n\nA -> C"), Some(3));
        assert_eq!(error("A | B\nA"), Some(2));
        assert_eq!(error("A | B\n\nA - B"), Some(3));
        assert_eq!(error("caption: nothing"), Some(1));
    }
}
