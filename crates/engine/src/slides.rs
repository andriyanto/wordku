//! The slides of a presentation, drawn: the same ones `presentation.create` writes as a
//! PowerPoint file ([`wordcraft_formats::pptx`]), for looking at them in the app and for a PDF.
//! What is on which slide and how large is the file's plan ([`pptx::plan`]); here each line of
//! text is broken and set in the font at hand.

use wordcraft_doc::{Document, Rgb};
use wordcraft_formats::pptx::fit::{self, Page, Table};
use wordcraft_formats::pptx::{self, Deck, FONT, colour};
use wordcraft_geom::Rect;
use wordcraft_layout::display::{Draw, PlainLine};
use wordcraft_render::{RenderOptions, Rendered};

/// A slide's size in points.
pub const WIDTH: f32 = fit::WIDTH;
pub const HEIGHT: f32 = fit::HEIGHT;

/// A presentation's slides, drawn.
#[derive(Clone, Debug)]
pub struct Slides {
    title: String,
    pages: Vec<(f32, f32, Vec<Draw>)>,
}

impl Slides {
    /// The cover of `deck` and its slides. The error says what in the deck is wrong.
    pub fn of(deck: &Deck) -> Result<Slides, String> {
        let plan = pptx::plan(deck)?;
        let mut pages = vec![(WIDTH, HEIGHT, cover(deck))];
        pages.extend(plan.iter().enumerate().map(|(i, page)| (WIDTH, HEIGHT, content(page, i + 2))));
        Ok(Slides { title: deck.title.trim().to_string(), pages })
    }

    /// How many there are, the cover among them.
    pub fn len(&self) -> usize {
        self.pages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    /// Slide `index` (from 0) as a picture `width` pixels wide; `None` past the last.
    pub fn render(&self, index: usize, width: u32) -> Option<Rendered> {
        let (w, h, draws) = self.pages.get(index)?;
        let scale = width.clamp(16, 7680) as f32 / w;
        Some(wordcraft_render::render_items(&Document::new(), draws, Rect::new(0.0, 0.0, *w, *h), scale, &RenderOptions::default()))
    }

    /// The slides as a PDF, one on a page.
    pub fn pdf(&self) -> Result<Vec<u8>, String> {
        wordcraft_pdf::export_drawn(&self.pages, &self.title).map_err(|e| e.to_string())
    }
}

fn rgb((r, g, b): (u8, u8, u8)) -> Rgb {
    Rgb(r, g, b)
}

fn block(x: f32, y: f32, w: f32, h: f32, color: (u8, u8, u8)) -> Draw {
    Draw::Fill { rect: Rect::new(x, y, w, h), color: rgb(color), alpha: 1.0, text_bg: false }
}

/// A text's look.
#[derive(Clone, Copy)]
struct Look {
    size: f32,
    bold: bool,
    color: (u8, u8, u8),
}

/// `text` on lines `across` wide: words go down whole, and one wider than a line is broken.
struct Block {
    lines: Vec<PlainLine>,
    look: Look,
    /// From one baseline to the next.
    step: f32,
}

impl Block {
    fn new(text: &str, look: Look, across: f32) -> Block {
        let line = |s: &str| PlainLine::new(s, FONT, look.bold, look.size);
        let mut lines = Vec::new();
        let mut now = String::new();
        for word in text.split_whitespace() {
            let longer = if now.is_empty() { word.to_string() } else { format!("{now} {word}") };
            if line(&longer).width <= across {
                now = longer;
                continue;
            }
            if !now.is_empty() {
                lines.push(line(&std::mem::take(&mut now)));
            }
            if line(word).width <= across {
                now = word.to_string();
                continue;
            }
            // As many letters as go on a line, one at least.
            for c in word.chars() {
                now.push(c);
                if line(&now).width > across && now.chars().count() > 1 {
                    now.pop();
                    lines.push(line(&std::mem::replace(&mut now, c.to_string())));
                }
            }
        }
        if !now.is_empty() || lines.is_empty() {
            lines.push(line(&now));
        }
        let step = lines.first().map_or(look.size * 1.2, |l| l.ascent + l.descent);
        Block { lines, look, step }
    }

    fn high(&self) -> f32 {
        self.lines.len() as f32 * self.step
    }

    /// Draw it with its top at `y`: from `x`, or with `right` ending there.
    fn draw(self, out: &mut Vec<Draw>, x: f32, mut y: f32, right: bool) {
        let (color, step) = (rgb(self.look.color), self.step);
        for line in self.lines {
            let (from, baseline) = (if right { x - line.width } else { x }, y + line.ascent);
            out.extend(line.draws(from, baseline, color, 1.0));
            y += step;
        }
    }
}

fn cover(deck: &Deck) -> Vec<Draw> {
    let mut out = vec![block(0.0, 0.0, WIDTH, HEIGHT, colour::MAIN)];
    let title = Block::new(&deck.title, Look { size: fit::cover_size(&deck.title), bold: true, color: colour::PAPER }, fit::ACROSS);
    let (top, high) = fit::COVER_TITLE;
    let y = top + high - title.high();
    title.draw(&mut out, fit::LEFT, y, false);
    if !deck.subtitle.trim().is_empty() {
        let look = Look { size: fit::COVER_UNDER_SIZE, bold: false, color: colour::PALE };
        Block::new(&deck.subtitle, look, fit::ACROSS).draw(&mut out, fit::LEFT, fit::COVER_UNDER.0, false);
    }
    out
}

/// A slide of the plan, the `number`-th shown.
fn content(page: &Page, number: usize) -> Vec<Draw> {
    let mut out = vec![block(0.0, 0.0, WIDTH, HEIGHT, colour::PAPER), block(0.0, 0.0, fit::BAND, HEIGHT, colour::MAIN)];
    let title = Block::new(&page.title, Look { size: page.title_size, bold: true, color: colour::MAIN }, fit::ACROSS);
    let y = fit::TITLE_TOP + fit::TITLE_HIGH - title.high();
    title.draw(&mut out, fit::LEFT, y, false);
    let mut y = fit::BODY_TOP;
    for (i, point) in page.points.iter().enumerate() {
        if i > 0 {
            y += fit::POINT_GAP;
        }
        let (size, x) = (fit::point_size(page.point_size, point.level), fit::LEFT + fit::indent(point.level));
        let bullet = if point.level == 0 { "•" } else { "–" };
        Block::new(bullet, Look { size, bold: false, color: colour::BULLET }, fit::HANG).draw(&mut out, x - fit::HANG, y, false);
        let text = Block::new(&point.text, Look { size, bold: false, color: colour::INK }, fit::LEFT + fit::ACROSS - x);
        let high = text.high();
        text.draw(&mut out, x, y, false);
        y += high;
    }
    if let Some(t) = &page.table {
        table(&mut out, t, y);
    }
    let look = Look { size: fit::NUMBER_SIZE, bold: false, color: colour::QUIET };
    let number = Block::new(&number.to_string(), look, 80.0);
    let y = fit::NUMBER.0 + (fit::NUMBER.1 - number.high()) / 2.0;
    number.draw(&mut out, fit::LEFT + fit::ACROSS, y, true);
    out
}

/// A table where it is planned, or under the points if those came out longer.
fn table(out: &mut Vec<Draw>, t: &Table, under: f32) {
    let mut y = t.top.max(under);
    for (r, (planned, cells)) in t.rows.iter().enumerate() {
        let look = Look { size: t.size, bold: r == 0, color: if r == 0 { colour::PAPER } else { colour::INK } };
        let texts: Vec<Block> = cells.iter().zip(&t.widths).map(|(cell, w)| Block::new(cell, look, (w - 2.0 * fit::CELL_SIDE).max(t.size))).collect();
        let high = texts.iter().map(|b| b.high() + 2.0 * fit::CELL_OVER).fold(*planned, f32::max);
        if r == 0 {
            out.push(block(fit::LEFT, y, fit::ACROSS, high, colour::MAIN));
        } else {
            out.push(block(fit::LEFT, y + high - 0.75, fit::ACROSS, 0.75, colour::RULE));
        }
        let mut x = fit::LEFT;
        for (c, (text, w)) in texts.into_iter().zip(&t.widths).enumerate() {
            let right = t.numbers.get(c).copied().unwrap_or(false);
            let top = y + (high - text.high()) / 2.0;
            text.draw(out, if right { x + w - fit::CELL_SIDE } else { x + fit::CELL_SIDE }, top, right);
            x += w;
        }
        y += high;
    }
}

#[cfg(test)]
mod tests {
    use wordcraft_formats::pptx::{Point, Slide};

    use super::*;

    fn deck() -> Deck {
        let point = |text: &str, level| Point { text: text.into(), level };
        let row = |cells: [&str; 2]| cells.map(str::to_string).to_vec();
        Deck {
            title: "Laporan Kesehatan".into(),
            subtitle: "Tirta Kencana".into(),
            slides: vec![
                Slide {
                    title: "Stunting".into(),
                    points: vec![point("Turun menjadi 18,5%", 0), point(&"kata panjang ".repeat(20), 1)],
                    table: vec![row(["Puskesmas", "Kasus"]), row(["Sukamaju", "589"])],
                    notes: "say".into(),
                },
                Slide { title: "x".repeat(100), ..Slide::default() },
            ],
        }
    }

    fn texts(draws: &[Draw]) -> String {
        draws.iter().filter_map(|d| if let Draw::Glyphs { text, .. } = d { Some(text.as_str()) } else { None }).collect::<Vec<_>>().join("|")
    }

    /// Every slide of the file is there, with what is on it, inside its edges.
    #[test]
    fn the_slides_are_the_files() {
        let slides = Slides::of(&deck()).unwrap();
        assert_eq!(slides.len(), pptx::write(&deck()).unwrap().1);
        assert_eq!(texts(&slides.pages[0].2), "Laporan Kesehatan|Tirta Kencana");
        let second = texts(&slides.pages[1].2);
        for part in ["Stunting", "•|Turun menjadi 18,5%", "–|kata panjang", "Puskesmas|Kasus", "Sukamaju|589", "|2"] {
            assert!(second.contains(part), "{part:?} is not in {second:?}");
        }
        for (_, _, draws) in &slides.pages {
            for d in draws {
                if let Draw::Glyphs { glyphs, text, .. } = d {
                    assert!(glyphs.iter().all(|(_, x, y)| (0.0..WIDTH).contains(x) && (0.0..HEIGHT).contains(y)), "{text:?} is off the slide");
                }
            }
        }
        assert!(Slides::of(&Deck::default()).is_err());
    }

    #[test]
    fn a_slide_is_a_picture_as_wide_as_asked() {
        let slides = Slides::of(&deck()).unwrap();
        let cover = slides.render(0, 480).unwrap();
        assert_eq!((cover.width, cover.height), (480, 270));
        let (r, g, b) = colour::MAIN;
        assert_eq!(cover.pixel(470, 5), [r, g, b, 255]);
        assert!(slides.render(slides.len(), 480).is_none());
    }

    /// The largest deck let through is drawn, however long its words are.
    #[test]
    fn long_words_are_broken() {
        let look = Look { size: 20.0, bold: false, color: colour::INK };
        let b = Block::new(&"W".repeat(50), look, 100.0);
        assert!(b.lines.len() > 5 && b.lines.iter().all(|l| l.width <= 100.0));
        assert_eq!(Block::new("", look, 100.0).lines.len(), 1);
        assert_eq!(Block::new("WW", look, 1.0).lines.len(), 2, "one letter at least goes on a line");
    }
}
