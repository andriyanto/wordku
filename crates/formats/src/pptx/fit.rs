//! What goes on which slide, and how large: a slide's content is set as large as it fits, and
//! divided over more slides when it does not fit at the smallest size.

use super::{MAX_LEVEL, Point, Slide};

/// The slide, in points (13.333 × 7.5 in, 16:9).
pub const WIDTH: f32 = 960.0;
pub const HEIGHT: f32 = 540.0;
/// The content's left edge and width.
pub const LEFT: f32 = 60.0;
pub const ACROSS: f32 = WIDTH - 2.0 * LEFT;
/// Where the title stands.
pub const TITLE_TOP: f32 = 34.0;
pub const TITLE_HIGH: f32 = 76.0;
/// Where the points and the table stand.
pub const BODY_TOP: f32 = 126.0;
pub const BODY_HIGH: f32 = 352.0;
/// Between the points and the table under them.
const GAP: f32 = 16.0;
/// Space over each point.
pub const POINT_GAP: f32 = 8.0;
/// A table cell's margins: at the sides, and over and under its text.
pub const CELL_SIDE: f32 = 12.0;
pub const CELL_OVER: f32 = 5.0;

/// The sizes tried for the points, and for a table's text.
pub const POINT_SIZES: [f32; 4] = [22.0, 20.0, 18.0, 16.0];
const TABLE_SIZES: [f32; 3] = [16.0, 14.0, 12.0];
/// How much of a line's height is over its size.
const LINE: f32 = 1.2;

/// The band along a slide's left edge.
pub const BAND: f32 = 14.0;
/// The cover's title (its text stands at the bottom) and the line under it (at the top): top
/// and height.
pub const COVER_TITLE: (f32, f32) = (120.0, 210.0);
pub const COVER_UNDER: (f32, f32) = (350.0, 90.0);
pub const COVER_UNDER_SIZE: f32 = 22.0;
/// The slide's number, at the right of the content: its top, height and size.
pub const NUMBER: (f32, f32) = (HEIGHT - 42.0, 20.0);
pub const NUMBER_SIZE: f32 = 12.0;
/// How far a point's bullet stands before its text.
pub const HANG: f32 = 18.0;

/// The size of the cover's title.
pub fn cover_size(title: &str) -> f32 {
    [44.0, 36.0, 30.0].into_iter().find(|s| lines(title, *s, ACROSS) * s * LINE <= COVER_TITLE.1).unwrap_or(30.0)
}

/// A slide as it is written: the content that fits on it, with its sizes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub title: String,
    pub title_size: f32,
    pub points: Vec<Point>,
    pub point_size: f32,
    /// The height the points take.
    pub points_high: f32,
    pub table: Option<Table>,
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub top: f32,
    pub size: f32,
    pub widths: Vec<f32>,
    /// Each row's height and cells; the first is the header.
    pub rows: Vec<(f32, Vec<String>)>,
    /// Columns of numbers, which stand at the right.
    pub numbers: Vec<bool>,
}

/// About how wide a letter is, in parts of the text's size.
fn wide(c: char) -> f32 {
    match c {
        'i' | 'j' | 'l' | 't' | 'f' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | ' ' | '(' | ')' => 0.3,
        'm' | 'w' | 'M' | 'W' | '%' | '@' => 0.9,
        c if c.is_uppercase() => 0.7,
        // Chinese, Japanese and Korean writing fills a square; so do most symbols past it.
        c if u32::from(c) >= 0x1100 => 1.0,
        _ => 0.56,
    }
}

fn text_wide(text: &str, size: f32) -> f32 {
    text.chars().map(wide).sum::<f32>() * size
}

/// How many lines `text` takes, `across` wide: words go down whole, and a word longer than a
/// line is broken.
pub(super) fn lines(text: &str, size: f32, across: f32) -> f32 {
    let across = across.max(size);
    let space = wide(' ') * size;
    let (mut lines, mut used) = (1.0_f32, 0.0_f32);
    for word in text.split_whitespace() {
        let long = text_wide(word, size);
        let after = if used > 0.0 { used + space + long } else { long };
        if after <= across {
            used = after;
            continue;
        }
        if used > 0.0 {
            lines += 1.0;
        }
        let more = (long / across).ceil().max(1.0) - 1.0;
        lines += more;
        used = long - more * across;
    }
    lines
}

/// The size of a point `level` deep, when those of the first level are `size`.
pub fn point_size(size: f32, level: u8) -> f32 {
    size - 2.0 * f32::from(level.min(MAX_LEVEL))
}

/// How far a point's text stands from the left.
pub fn indent(level: u8) -> f32 {
    22.0 + 24.0 * f32::from(level.min(MAX_LEVEL))
}

fn point_high(p: &Point, size: f32) -> f32 {
    let size = point_size(size, p.level);
    lines(&p.text, size, ACROSS - indent(p.level)) * size * LINE + POINT_GAP
}

fn points_high(points: &[Point], size: f32) -> f32 {
    points.iter().map(|p| point_high(p, size)).sum()
}

/// Whether a cell reads as a number (an amount, a share, a date's year), or says nothing.
fn number(cell: &str) -> bool {
    let cell = cell.trim();
    let digits = cell.chars().filter(char::is_ascii_digit).count();
    let letters = cell.chars().filter(|c| c.is_alphabetic()).count();
    matches!(cell, "" | "-" | "–" | "—") || (digits > 0 && letters <= 3 && digits >= letters)
}

/// The columns' widths, by the longest text in each, together as wide as the content.
fn widths(rows: &[Vec<String>], cols: usize) -> Vec<f32> {
    let share: Vec<f32> =
        (0..cols).map(|c| rows.iter().filter_map(|r| r.get(c)).map(|cell| text_wide(cell, 1.0)).fold(0.0, f32::max).clamp(5.0, 28.0)).collect();
    let all: f32 = share.iter().sum::<f32>().max(1.0);
    share.iter().map(|s| s / all * ACROSS).collect()
}

/// `rows` (the first a header) as one or more tables that fit: the first `room` high, at `top`,
/// when it all goes there; otherwise each on a slide of its own under its title.
fn tables(rows: &[Vec<String>], top: f32, room: f32, whole: bool) -> Result<Vec<Table>, String> {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let Some((header, body)) = rows.split_first().filter(|_| cols > 0) else { return Ok(Vec::new()) };
    let widths = widths(rows, cols);
    let numbers: Vec<bool> = (0..cols)
        .map(|c| {
            let mut cells = body.iter().filter_map(|r| r.get(c)).peekable();
            cells.peek().is_some() && cells.clone().any(|x| x.chars().any(|c| c.is_ascii_digit())) && cells.all(|x| number(x))
        })
        .collect();
    let full = |row: &Vec<String>| -> Vec<String> { (0..cols).map(|c| row.get(c).cloned().unwrap_or_default()).collect() };
    let high = |row: &Vec<String>, size: f32| {
        let most = row.iter().zip(&widths).map(|(cell, w)| lines(cell, size, w - 2.0 * CELL_SIDE)).fold(1.0, f32::max);
        most * size * LINE + 2.0 * CELL_OVER
    };
    let table = |size: f32, top: f32, rows: Vec<(f32, Vec<String>)>| Table { top, size, widths: widths.clone(), rows, numbers: numbers.clone() };
    for size in TABLE_SIZES {
        let set: Vec<(f32, Vec<String>)> = rows.iter().map(|r| (high(r, size), full(r))).collect();
        if set.iter().map(|(h, _)| h).sum::<f32>() <= room {
            return Ok(vec![table(size, top, set)]);
        }
    }
    if whole {
        return Ok(Vec::new());
    }
    let size = TABLE_SIZES.last().copied().unwrap_or(12.0);
    let head = (high(header, size), full(header));
    let mut out = Vec::new();
    let mut set = vec![head.clone()];
    let mut used = head.0;
    for (i, row) in body.iter().enumerate() {
        let h = high(row, size);
        if head.0 + h > room {
            return Err(format!("table row {} is too tall for a slide; shorten its cells or the header's", i + 2));
        }
        if used + h > room {
            out.push(table(size, top, std::mem::replace(&mut set, vec![head.clone()])));
            used = head.0;
        }
        used += h;
        set.push((h, full(row)));
    }
    out.push(table(size, top, set));
    Ok(out)
}

/// The slides `slide` is written as.
pub(super) fn pages(slide: &Slide) -> Result<Vec<Page>, String> {
    let title_size = if lines(&slide.title, 30.0, ACROSS) <= 2.0 { 30.0 } else { 24.0 };
    let mut out: Vec<Page> = Vec::new();
    // All on one slide, if a size of the points leaves the table room.
    if !slide.points.is_empty() && !slide.table.is_empty() {
        for size in POINT_SIZES {
            let high = points_high(&slide.points, size);
            let top = BODY_TOP + high + GAP;
            if let Some(table) = tables(&slide.table, top, BODY_TOP + BODY_HIGH - top, true)?.pop() {
                out.push(Page { points: slide.points.clone(), point_size: size, points_high: high, table: Some(table), ..Page::default() });
                break;
            }
        }
    }
    if out.is_empty() {
        let fits = POINT_SIZES.into_iter().find(|size| points_high(&slide.points, *size) <= BODY_HIGH);
        // Over more slides the text need not be the smallest.
        let size = fits.unwrap_or(18.0);
        let mut page = Page { point_size: size, ..Page::default() };
        for p in &slide.points {
            let high = point_high(p, size);
            if page.points_high + high > BODY_HIGH && !page.points.is_empty() {
                out.push(std::mem::replace(&mut page, Page { point_size: size, ..Page::default() }));
            }
            page.points_high += high;
            page.points.push(p.clone());
        }
        if !page.points.is_empty() {
            out.push(page);
        }
        for table in tables(&slide.table, BODY_TOP, BODY_HIGH, false)? {
            out.push(Page { table: Some(table), ..Page::default() });
        }
    }
    if out.is_empty() {
        out.push(Page::default());
    }
    let count = out.len();
    for (i, page) in out.iter_mut().enumerate() {
        page.title_size = title_size;
        page.title = if count > 1 { format!("{} ({}/{count})", slide.title.trim(), i + 1) } else { slide.title.trim().to_string() };
        // What the speaker says goes with the first.
        if i == 0 {
            page.notes = slide.notes.clone();
        }
    }
    Ok(out)
}
