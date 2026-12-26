//! Writes a deck as a PresentationML package.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use super::fit::{
    ACROSS, BODY_HIGH, BODY_TOP, CELL_OVER, CELL_SIDE, HEIGHT, LEFT, POINT_GAP, POINT_SIZES, Page, TITLE_HIGH, TITLE_TOP, Table, WIDTH, indent,
    lines, pages, point_size,
};
use super::{Deck, MAX_LEVEL};

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const GROUP: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
/// The one theme's font: on Windows and macOS, and replaced by its metric twin on Linux.
const FONT: &str = "Arial";

/// `text` as XML character data on one line: what XML 1.0 cannot hold is left out.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => out.push(' '),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Points as English Metric Units, 12700 to a point.
#[allow(clippy::cast_possible_truncation)]
fn emu(pt: f32) -> i64 {
    (f64::from(pt) * 12_700.0).round() as i64
}

/// A text size in the format's hundredths of a point.
#[allow(clippy::cast_possible_truncation)]
fn hundredths(pt: f32) -> i32 {
    (pt * 100.0).round() as i32
}

fn frame(tag: &str, x: f32, y: f32, w: f32, h: f32) -> String {
    format!(r#"<{tag}><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></{tag}>"#, emu(x), emu(y), emu(w), emu(h))
}

/// A placeholder: `ph` its attributes, `place` its frame (empty: the layout's), `body` its text.
fn holder(id: u32, name: &str, ph: &str, place: &str, fit: &str, body: &str) -> String {
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph {ph}/></p:nvPr></p:nvSpPr><p:spPr>{place}</p:spPr><p:txBody>{fit}<a:lstStyle/>{body}</p:txBody></p:sp>"#
    )
}

fn number_holder(id: u32, place: &str) -> String {
    let body = r#"<a:p><a:fld id="{5F0C8A52-6B1D-4C3E-9A47-2D8E71B0C394}" type="slidenum"><a:rPr/><a:t>‹#›</a:t></a:fld><a:endParaRPr/></a:p>"#;
    holder(id, "Slide Number", r#"type="sldNum" sz="quarter" idx="12""#, place, "<a:bodyPr/>", body)
}

fn relationships(list: &[(String, &str, String)]) -> String {
    let mut out = format!(r#"{DECL}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (id, kind, target) in list {
        let kind = if kind.contains("://") { (*kind).to_string() } else { format!("{REL}/{kind}") };
        let _ = write!(out, r#"<Relationship Id="{id}" Type="{kind}" Target="{target}"/>"#);
    }
    out + "</Relationships>"
}

fn rel(id: &str, kind: &'static str, target: impl Into<String>) -> (String, &'static str, String) {
    (id.to_string(), kind, target.into())
}

/// The theme: this project's own colours.
fn theme() -> String {
    let colours = [
        ("dk1", "1B2430"),
        ("lt1", "FFFFFF"),
        ("dk2", "0F4C5C"),
        ("lt2", "EEF3F4"),
        ("accent1", "0F4C5C"),
        ("accent2", "D9682E"),
        ("accent3", "5B8E7D"),
        ("accent4", "E9B44C"),
        ("accent5", "7A6C9D"),
        ("accent6", "B5483A"),
        ("hlink", "0B6FA4"),
        ("folHlink", "6B5B95"),
    ];
    let mut scheme = String::new();
    for (name, rgb) in colours {
        let _ = write!(scheme, r#"<a:{name}><a:srgbClr val="{rgb}"/></a:{name}>"#);
    }
    let font = format!(r#"<a:latin typeface="{FONT}"/><a:ea typeface=""/><a:cs typeface=""/>"#);
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let line = |w: u32| format!(r#"<a:ln w="{w}">{fill}<a:prstDash val="solid"/></a:ln>"#);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!(
        r#"{DECL}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="WordKu"><a:themeElements><a:clrScheme name="WordKu">{scheme}</a:clrScheme><a:fontScheme name="WordKu"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name="WordKu"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst>{effect}{effect}{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#,
        line(6350),
        line(12700),
        line(19050)
    )
}

const COLOUR_MAP: &str = r#"bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink""#;

fn title_place() -> String {
    frame("a:xfrm", LEFT, TITLE_TOP, ACROSS, TITLE_HIGH)
}

fn body_place(high: f32) -> String {
    frame("a:xfrm", LEFT, BODY_TOP, ACROSS, high)
}

fn master() -> String {
    let text = |s: &str| format!("<a:p><a:r><a:rPr/><a:t>{s}</a:t></a:r></a:p>");
    let edge = r#"<a:bodyPr vert="horz" wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="ANCHOR"><a:normAutofit/></a:bodyPr>"#;
    let title = holder(2, "Title", r#"type="title""#, &title_place(), &edge.replace("ANCHOR", "b"), &text("Title"));
    let body = holder(3, "Text", r#"type="body" idx="1""#, &body_place(BODY_HIGH), &edge.replace("ANCHOR", "t"), &text("Text"));
    let number = holder(
        4,
        "Slide Number",
        r#"type="sldNum" sz="quarter" idx="4""#,
        &frame("a:xfrm", WIDTH - LEFT - 80.0, HEIGHT - 42.0, 80.0, 20.0),
        &edge.replace("ANCHOR", "ctr"),
        r#"<a:p><a:pPr algn="r"/><a:fld id="{5F0C8A52-6B1D-4C3E-9A47-2D8E71B0C394}" type="slidenum"><a:rPr sz="1200"><a:solidFill><a:srgbClr val="5B6770"/></a:solidFill></a:rPr><a:t>‹#›</a:t></a:fld></a:p>"#,
    )
    // The size and side of the number are the list style's, so that a slide's own takes them.
    .replace(
        "<a:lstStyle/>",
        r#"<a:lstStyle><a:lvl1pPr algn="r"><a:defRPr sz="1200"><a:solidFill><a:srgbClr val="5B6770"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></a:lstStyle>"#,
    );
    // A band of the theme's colour along the left edge.
    let band = format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="5" name="Band"/><p:cNvSpPr/><p:nvPr userDrawn="1"/></p:nvSpPr><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr/></a:p></p:txBody></p:sp>"#,
        frame("a:xfrm", 0.0, 0.0, 14.0, HEIGHT)
    );
    let face = r#"<a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/>"#;
    let mut levels = String::new();
    for n in 0..9_u8 {
        let level = n.min(MAX_LEVEL);
        let _ = write!(
            levels,
            r#"<a:lvl{}pPr marL="{}" indent="{}" algn="l"><a:lnSpc><a:spcPct val="100000"/></a:lnSpc><a:spcBef><a:spcPts val="{}"/></a:spcBef><a:buClr><a:schemeClr val="accent2"/></a:buClr><a:buFont typeface="{FONT}"/><a:buChar char="{}"/><a:defRPr sz="{}"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill>{face}</a:defRPr></a:lvl{}pPr>"#,
            n + 1,
            emu(indent(level)),
            emu(-18.0),
            hundredths(POINT_GAP),
            if level == 0 { "•" } else { "–" },
            hundredths(point_size(POINT_SIZES[0], level)),
            n + 1
        );
    }
    format!(
        r#"{DECL}<p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg1"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{GROUP}{band}{title}{body}{number}</p:spTree></p:cSld><p:clrMap {COLOUR_MAP}/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/><p:sldLayoutId id="2147483650" r:id="rId2"/><p:sldLayoutId id="2147483651" r:id="rId3"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn="l"><a:lnSpc><a:spcPct val="100000"/></a:lnSpc><a:spcBef><a:spcPct val="0"/></a:spcBef><a:buNone/><a:defRPr sz="3000" b="1"><a:solidFill><a:schemeClr val="tx2"/></a:solidFill><a:latin typeface="+mj-lt"/><a:ea typeface="+mj-ea"/><a:cs typeface="+mj-cs"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle>{levels}</p:bodyStyle><p:otherStyle/></p:txStyles></p:sldMaster>"#
    )
}

/// The layouts: the cover, a title over content, and a title alone (over a table).
fn layouts() -> [String; 3] {
    let prompt = |s: &str| format!("<a:p><a:r><a:rPr/><a:t>{s}</a:t></a:r></a:p>");
    let layout = |kind: &str, name: &str, bg: &str, bands: &str, shapes: &str| {
        format!(
            r#"{DECL}<p:sldLayout {NS} type="{kind}" preserve="1"{bands}><p:cSld name="{name}">{bg}<p:spTree>{GROUP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#
        )
    };
    let on_dark = |size: i32, bold: u8, colour: &str| {
        format!(
            r#"<a:lstStyle><a:lvl1pPr marL="0" indent="0" algn="l"><a:buNone/><a:defRPr sz="{size}" b="{bold}"><a:solidFill><a:schemeClr val="{colour}"/></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>"#
        )
    };
    let cover_title =
        holder(2, "Title", r#"type="ctrTitle""#, &frame("a:xfrm", LEFT, 120.0, ACROSS, 210.0), r#"<a:bodyPr anchor="b"/>"#, &prompt("Title"))
            .replace("<a:lstStyle/>", &on_dark(4400, 1, "bg1"));
    let cover_under = holder(
        3,
        "Subtitle",
        r#"type="subTitle" idx="1""#,
        &frame("a:xfrm", LEFT, 350.0, ACROSS, 90.0),
        r#"<a:bodyPr anchor="t"/>"#,
        &prompt("Subtitle"),
    )
    .replace("<a:lstStyle/>", &on_dark(2200, 0, "bg2"));
    let title = holder(2, "Title", r#"type="title""#, "", "<a:bodyPr/>", &prompt("Title"));
    let body = holder(3, "Content", r#"idx="1""#, "", "<a:bodyPr/>", &prompt("Text"));
    let dark = r#"<p:bg><p:bgPr><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>"#;
    [
        layout("title", "Cover", dark, r#" showMasterSp="0""#, &format!("{cover_title}{cover_under}")),
        layout("obj", "Title and Content", "", "", &format!("{title}{body}{}", number_holder(4, ""))),
        layout("titleOnly", "Title Only", "", "", &format!("{title}{}", number_holder(4, ""))),
    ]
}

/// A paragraph of one run; `size` when it is not the layout's own.
fn paragraph(props: &str, size: Option<f32>, text: &str) -> String {
    let size = size.map(|s| format!(r#" sz="{}""#, hundredths(s))).unwrap_or_default();
    format!(r#"<a:p>{props}<a:r><a:rPr{size} dirty="0"/><a:t>{}</a:t></a:r></a:p>"#, esc(text.trim()))
}

fn slide(shapes: &str) -> String {
    format!(r#"{DECL}<p:sld {NS}><p:cSld><p:spTree>{GROUP}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#)
}

fn cover(deck: &Deck) -> String {
    let size = [44.0, 36.0, 30.0].into_iter().find(|s| lines(&deck.title, *s, ACROSS) * s * 1.2 <= 210.0).unwrap_or(30.0);
    let mut shapes = holder(2, "Title", r#"type="ctrTitle""#, "", "<a:bodyPr/>", &paragraph("", (size < 44.0).then_some(size), &deck.title));
    if !deck.subtitle.trim().is_empty() {
        shapes += &holder(3, "Subtitle", r#"type="subTitle" idx="1""#, "", "<a:bodyPr/>", &paragraph("", None, &deck.subtitle));
    }
    slide(&shapes)
}

fn table_frame(id: u32, t: &Table) -> String {
    let high: f32 = t.rows.iter().map(|(h, _)| h).sum();
    let mut grid = String::new();
    for w in &t.widths {
        let _ = write!(grid, r#"<a:gridCol w="{}"/>"#, emu(*w));
    }
    let mut rows = String::new();
    let none = |side: &str| format!(r#"<a:{side} w="0"><a:noFill/></a:{side}>"#);
    for (r, (h, cells)) in t.rows.iter().enumerate() {
        let _ = write!(rows, r#"<a:tr h="{}">"#, emu(*h));
        for (c, cell) in cells.iter().enumerate() {
            let side = if t.numbers.get(c).copied().unwrap_or(false) { "r" } else { "l" };
            let (bold, colour, fill) =
                if r == 0 { (1, "bg1", r#"<a:solidFill><a:schemeClr val="accent1"/></a:solidFill>"#) } else { (0, "tx1", "<a:noFill/>") };
            let run = format!(r#"sz="{}" b="{bold}" dirty="0""#, hundredths(t.size));
            let look = format!(r#"<a:solidFill><a:schemeClr val="{colour}"/></a:solidFill>"#);
            let text = esc(cell.trim());
            let text = if text.is_empty() {
                format!("<a:endParaRPr {run}>{look}</a:endParaRPr>")
            } else {
                format!("<a:r><a:rPr {run}>{look}</a:rPr><a:t>{text}</a:t></a:r>")
            };
            let _ = write!(
                rows,
                r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr algn="{side}"/>{text}</a:p></a:txBody><a:tcPr marL="{m}" marR="{m}" marT="{v}" marB="{v}" anchor="ctr">{}{}{}<a:lnB w="9525"><a:solidFill><a:srgbClr val="C9D3D6"/></a:solidFill></a:lnB>{fill}</a:tcPr></a:tc>"#,
                none("lnL"),
                none("lnR"),
                none("lnT"),
                m = emu(CELL_SIDE),
                v = emu(CELL_OVER),
            );
        }
        rows += "</a:tr>";
    }
    format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Table"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>{}<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr firstRow="1"/><a:tblGrid>{grid}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
        frame("p:xfrm", LEFT, t.top, ACROSS, high)
    )
}

/// A slide, and which layout it uses (its number).
fn content(page: &Page) -> (String, u8) {
    let mut shapes =
        holder(2, "Title", r#"type="title""#, "", "<a:bodyPr/>", &paragraph("", (page.title_size < 30.0).then_some(page.title_size), &page.title));
    if !page.points.is_empty() {
        let mut text = String::new();
        for p in &page.points {
            let level = p.level.min(MAX_LEVEL);
            let props = if level > 0 { format!(r#"<a:pPr lvl="{level}"/>"#) } else { String::new() };
            text += &paragraph(&props, (page.point_size < POINT_SIZES[0]).then(|| point_size(page.point_size, level)), &p.text);
        }
        // Over a table the points keep to their own height.
        let place = if page.table.is_some() { body_place(page.points_high) } else { String::new() };
        shapes += &holder(3, "Content", r#"idx="1""#, &place, "<a:bodyPr/>", &text);
    }
    if let Some(table) = &page.table {
        shapes += &table_frame(4, table);
    }
    shapes += &number_holder(5, "");
    (slide(&shapes), if page.points.is_empty() { 3 } else { 2 })
}

fn notes_master() -> String {
    let picture = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg" idx="2"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="1143000"/><a:ext cx="5486400" cy="3086100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="12700"><a:solidFill><a:prstClr val="black"/></a:solidFill></a:ln></p:spPr></p:sp>"#;
    let text = holder(
        3,
        "Notes",
        r#"type="body" sz="quarter" idx="3""#,
        r#"<a:xfrm><a:off x="685800" y="4400550"/><a:ext cx="5486400" cy="3600450"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#,
        "<a:bodyPr/>",
        "<a:p><a:r><a:rPr/><a:t>Notes</a:t></a:r></a:p>",
    );
    format!(
        r#"{DECL}<p:notesMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg1"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{GROUP}{picture}{text}</p:spTree></p:cSld><p:clrMap {COLOUR_MAP}/><p:notesStyle><a:lvl1pPr marL="0" algn="l"><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>"#
    )
}

fn notes_page(notes: &str) -> String {
    let picture = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp>"#;
    let text: String = notes.trim().lines().map(|l| paragraph("", None, l)).collect();
    let body = holder(3, "Notes", r#"type="body" idx="1""#, "", "<a:bodyPr/>", &text);
    format!(
        r#"{DECL}<p:notes {NS}><p:cSld><p:spTree>{GROUP}{picture}{body}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#
    )
}

/// `deck` as the bytes of a `.pptx`, and how many slides it came to (the cover, and each slide
/// with those its content went on to). The error says what in the deck is wrong.
pub fn write(deck: &Deck) -> Result<(Vec<u8>, usize), String> {
    deck.check()?;
    let mut set = Vec::new();
    for (i, s) in deck.slides.iter().enumerate() {
        set.extend(pages(s).map_err(|e| format!("slide {}: {e}", i + 1))?);
    }
    let count = set.len() + 1;
    let mut parts: Vec<(String, String)> = vec![
        ("ppt/theme/theme1.xml".into(), theme()),
        ("ppt/theme/theme2.xml".into(), theme()),
        ("ppt/slideMasters/slideMaster1.xml".into(), master()),
        ("ppt/notesMasters/notesMaster1.xml".into(), notes_master()),
        ("ppt/notesMasters/_rels/notesMaster1.xml.rels".into(), relationships(&[rel("rId1", "theme", "../theme/theme2.xml")])),
    ];
    let mut under = vec![rel("rId4", "theme", "../theme/theme1.xml")];
    for (i, layout) in layouts().into_iter().enumerate() {
        let n = i + 1;
        parts.push((format!("ppt/slideLayouts/slideLayout{n}.xml"), layout));
        parts.push((
            format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"),
            relationships(&[rel("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]),
        ));
        under.push(rel(&format!("rId{n}"), "slideLayout", format!("../slideLayouts/slideLayout{n}.xml")));
    }
    parts.push(("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(), relationships(&under)));

    let mut show = vec![
        rel("rId1", "slideMaster", "slideMasters/slideMaster1.xml"),
        rel("rId2", "notesMaster", "notesMasters/notesMaster1.xml"),
        rel("rId3", "theme", "theme/theme1.xml"),
    ];
    let mut order = String::new();
    let mut add = |n: usize, xml: String, layout: u8, notes: &str| {
        let mut rels = vec![rel("rId1", "slideLayout", format!("../slideLayouts/slideLayout{layout}.xml"))];
        if !notes.trim().is_empty() {
            rels.push(rel("rId2", "notesSlide", format!("../notesSlides/notesSlide{n}.xml")));
            parts.push((format!("ppt/notesSlides/notesSlide{n}.xml"), notes_page(notes)));
            parts.push((
                format!("ppt/notesSlides/_rels/notesSlide{n}.xml.rels"),
                relationships(&[
                    rel("rId1", "notesMaster", "../notesMasters/notesMaster1.xml"),
                    rel("rId2", "slide", format!("../slides/slide{n}.xml")),
                ]),
            ));
        }
        parts.push((format!("ppt/slides/slide{n}.xml"), xml));
        parts.push((format!("ppt/slides/_rels/slide{n}.xml.rels"), relationships(&rels)));
        let id = format!("rId{}", n + 3);
        let _ = write!(order, r#"<p:sldId id="{}" r:id="{id}"/>"#, 255 + n);
        show.push(rel(&id, "slide", format!("slides/slide{n}.xml")));
    };
    add(1, cover(deck), 1, "");
    for (i, page) in set.iter().enumerate() {
        let (xml, layout) = content(page);
        add(i + 2, xml, layout, &page.notes);
    }
    parts.push((
        "ppt/presentation.xml".into(),
        format!(
            r#"{DECL}<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="rId2"/></p:notesMasterIdLst><p:sldIdLst>{order}</p:sldIdLst><p:sldSz cx="{}" cy="{}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#,
            emu(WIDTH),
            emu(HEIGHT)
        ),
    ));
    parts.push(("ppt/_rels/presentation.xml.rels".into(), relationships(&show)));
    parts.push((
        "docProps/core.xml".into(),
        format!(
            r#"{DECL}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
            esc(deck.title.trim())
        ),
    ));
    parts.push((
        "docProps/app.xml".into(),
        format!(
            r#"{DECL}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>WordKu</Application><Slides>{count}</Slides></Properties>"#
        ),
    ));
    parts.push((
        "_rels/.rels".into(),
        relationships(&[
            rel("rId1", "officeDocument", "ppt/presentation.xml"),
            rel("rId2", "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml"),
            rel("rId3", "extended-properties", "docProps/app.xml"),
        ]),
    ));
    package(&parts).map(|bytes| (bytes, count)).map_err(|e| format!("the presentation could not be packed: {e}"))
}

/// The content type of a part, by the folder it is in.
fn content_type(name: &str) -> Option<&'static str> {
    Some(match name.rsplit_once('/')?.0 {
        "ppt/theme" => "application/vnd.openxmlformats-officedocument.theme+xml",
        "ppt/slideMasters" => "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml",
        "ppt/slideLayouts" => "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml",
        "ppt/slides" => "application/vnd.openxmlformats-officedocument.presentationml.slide+xml",
        "ppt/notesMasters" => "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml",
        "ppt/notesSlides" => "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml",
        "ppt" => "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        "docProps" if name.ends_with("core.xml") => "application/vnd.openxmlformats-package.core-properties+xml",
        "docProps" => "application/vnd.openxmlformats-officedocument.extended-properties+xml",
        _ => return None,
    })
}

fn package(parts: &[(String, String)]) -> Result<Vec<u8>, String> {
    let mut types = format!(
        r#"{DECL}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>"#
    );
    for (name, _) in parts {
        if let Some(kind) = content_type(name) {
            let _ = write!(types, r#"<Override PartName="/{name}" ContentType="{kind}"/>"#);
        }
    }
    types += "</Types>";
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let all = std::iter::once(("[Content_Types].xml", types.as_str())).chain(parts.iter().map(|(n, x)| (n.as_str(), x.as_str())));
    for (name, xml) in all {
        zip.start_file(name, deflated).map_err(|e| e.to_string())?;
        zip.write_all(xml.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}
