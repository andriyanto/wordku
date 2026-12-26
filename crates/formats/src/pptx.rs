//! Presentations (`.pptx`, ECMA-376 Part 1 §19 PresentationML): [`write`] makes one from a
//! [`Deck`] (a cover, then slides of a title, points, a table and speaker notes), and
//! [`read_text`] gives the text of one as Markdown.
//!
//! A deck says what is on the slides; where it goes is decided here. Text that does not fit is
//! set smaller, down to a size still readable across a room, and what does not fit then goes on
//! a slide of its own with the same title. Everything is real slide content (placeholders of the
//! slide's layout, a table, a notes page), so it can be edited in any presentation program.
//!
//! The one theme is original: its colours are written here, and its font is named, not embedded.
//!
//! What fits is estimated from average letter widths, not from a font: the program that opens
//! the file picks the font, so there is none to measure.

pub mod fit;
mod read;
mod write;

#[cfg(test)]
mod tests;

pub use read::read_text;
pub use write::write;

/// The most slides asked for in one deck. Longer than any talk; it bounds the file.
pub const MAX_SLIDES: usize = 100;
/// The longest title of a slide, in characters: two lines of it fit over the slide's content.
pub const MAX_TITLE: usize = 120;
/// The longest title and subtitle of the cover.
pub const MAX_COVER: usize = 160;
/// The most points on a slide, and the longest one.
pub const MAX_POINTS: usize = 60;
pub const MAX_POINT: usize = 600;
/// The largest table, and the longest cell.
pub const MAX_ROWS: usize = 200;
pub const MAX_COLS: usize = 10;
pub const MAX_CELL: usize = 200;
/// The longest speaker notes of a slide.
pub const MAX_NOTES: usize = 10_000;
/// The deepest level of a point (0 is the first).
pub const MAX_LEVEL: u8 = 2;

/// The theme's colours, for the file and for drawing the same slides elsewhere (red, green, blue).
pub mod colour {
    /// Text on a slide.
    pub const INK: (u8, u8, u8) = (0x1B, 0x24, 0x30);
    pub const PAPER: (u8, u8, u8) = (0xFF, 0xFF, 0xFF);
    /// The cover, titles, a table's header and the band at a slide's edge.
    pub const MAIN: (u8, u8, u8) = (0x0F, 0x4C, 0x5C);
    /// The cover's second line.
    pub const PALE: (u8, u8, u8) = (0xEE, 0xF3, 0xF4);
    /// The points' bullets.
    pub const BULLET: (u8, u8, u8) = (0xD9, 0x68, 0x2E);
    /// The slide's number.
    pub const QUIET: (u8, u8, u8) = (0x5B, 0x67, 0x70);
    /// The lines between a table's rows.
    pub const RULE: (u8, u8, u8) = (0xC9, 0xD3, 0xD6);

    /// As the file writes one.
    pub(super) fn hex((r, g, b): (u8, u8, u8)) -> String {
        format!("{r:02X}{g:02X}{b:02X}")
    }
}

/// The theme's font: on Windows and macOS, and replaced by its metric twin on Linux.
pub const FONT: &str = "Arial";

/// What a presentation holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Deck {
    /// The cover's title.
    pub title: String,
    /// The line under it; empty for none.
    pub subtitle: String,
    pub slides: Vec<Slide>,
}

/// One slide's content.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slide {
    pub title: String,
    pub points: Vec<Point>,
    /// Rows of cells, the first one the header; empty for no table. Short rows are filled up.
    pub table: Vec<Vec<String>>,
    /// Speaker notes; empty for none.
    pub notes: String,
}

/// A point of a slide.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub text: String,
    /// 0 for a point, 1 and 2 for points under one.
    pub level: u8,
}

/// The slides `deck` comes to after its cover, laid out: what [`write`] writes, for drawing them
/// elsewhere. The error says what in the deck is wrong.
pub fn plan(deck: &Deck) -> Result<Vec<fit::Page>, String> {
    deck.check()?;
    let mut set = Vec::new();
    for (i, s) in deck.slides.iter().enumerate() {
        set.extend(fit::pages(s).map_err(|e| format!("slide {}: {e}", i + 1))?);
    }
    Ok(set)
}

impl Deck {
    /// What is wrong with the deck, said so that whoever wrote it can put it right.
    fn check(&self) -> Result<(), String> {
        let long = |what: &str, text: &str, max: usize| match text.chars().count() {
            n if n > max => Err(format!("{what} has {n} characters; at most {max} fit")),
            _ => Ok(()),
        };
        let many = |what: &str, n: usize, max: usize| if n > max { Err(format!("{what}: {n}, and at most {max} are allowed")) } else { Ok(()) };
        if self.title.trim().is_empty() {
            return Err("the presentation has no title".into());
        }
        if self.slides.is_empty() {
            return Err("the presentation has no slides".into());
        }
        long("the presentation's title", &self.title, MAX_COVER)?;
        long("the subtitle", &self.subtitle, MAX_COVER)?;
        many("slides", self.slides.len(), MAX_SLIDES)?;
        for (i, slide) in self.slides.iter().enumerate() {
            let at = format!("slide {}", i + 1);
            if slide.title.trim().is_empty() {
                return Err(format!("{at} has no title"));
            }
            long(&format!("{at}: the title"), &slide.title, MAX_TITLE)?;
            long(&format!("{at}: the notes"), &slide.notes, MAX_NOTES)?;
            many(&format!("{at}: points"), slide.points.len(), MAX_POINTS)?;
            for (n, point) in slide.points.iter().enumerate() {
                long(&format!("{at}: point {}", n + 1), &point.text, MAX_POINT)?;
            }
            many(&format!("{at}: table rows"), slide.table.len(), MAX_ROWS)?;
            for (r, row) in slide.table.iter().enumerate() {
                many(&format!("{at}: columns of table row {}", r + 1), row.len(), MAX_COLS)?;
                for cell in row {
                    long(&format!("{at}: a cell of table row {}", r + 1), cell, MAX_CELL)?;
                }
            }
        }
        Ok(())
    }
}
