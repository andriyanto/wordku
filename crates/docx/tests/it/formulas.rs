//! Formulas (Insert › Formula) keep being formulas through DOCX: a hidden bookmark
//! (`_WarkahFormula1`…, `_WordKuFormula1`… in a file WordKu wrote) around the display equation marks them, and Word keeps hidden bookmarks.
//! The markup Word would write back is synthetic, from ECMA-376 §17.13.6 (bookmarks) and §22.1
//! (math).

use std::io::Write;

use warkah_doc::math::{Math, MathJc};
use warkah_doc::props::{Align, CharProps};
use warkah_doc::{Block, Document, InlineObject, Paragraph};
use warkah_docx::{read, write};

fn formula_para(linear: &str, align: Option<Align>) -> Paragraph {
    let mut p = Paragraph::with_text("", CharProps::default());
    let math = Math { formula: true, ..Default::default() };
    p.insert_object(0, InlineObject::Equation { linear: linear.into(), display: true, math }, &CharProps::default()).unwrap();
    p.props.align = align;
    p
}

fn document_xml(docx: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/document.xml").unwrap(), &mut s).unwrap();
    s
}

/// (formula?, display?, jc, linear) of each equation in the body, in order.
fn equations(d: &Document) -> Vec<(bool, bool, MathJc, String)> {
    d.body
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None })
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| match o {
            InlineObject::Equation { linear, display, math } => Some((math.formula, *display, math.jc, linear.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn formulas_stay_formulas_through_save_and_open() {
    let mut d = Document::new();
    d.body = vec![
        Block::Para(Paragraph::with_text("Data:", CharProps::default())).into(),
        Block::Para(formula_para("L≔6", None)).into(),
        Block::Para(formula_para("q≔2.5", Some(Align::Center))).into(),
    ];
    // An equation beside them stays an equation.
    let mut eq = Paragraph::with_text("", CharProps::default());
    eq.insert_object(0, InlineObject::Equation { linear: "E=mc^2".into(), display: true, math: Math::default() }, &CharProps::default()).unwrap();
    d.body.push(Block::Para(eq).into());
    let bytes = write(&d).unwrap();
    let xml = document_xml(&bytes);
    assert!(xml.contains(r#"w:name="_WarkahFormula1"/><m:oMathPara><m:oMathParaPr><m:jc m:val="left"/>"#), "a formula starts at the left: {xml}");
    assert!(xml.contains(r#"w:name="_WarkahFormula2"/>"#), "{xml}");
    assert!(!xml.contains("_WarkahFormula3") && !xml.contains("_WordKuFormula"), "the equation has no mark: {xml}");
    assert!(xml.contains(r#"<m:jc m:val="center"/>"#), "a centred paragraph centres its formula: {xml}");
    let r = read(&bytes).unwrap();
    let got = equations(&r);
    assert_eq!(got.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(), [(true, true), (true, true), (false, true)]);
    assert_eq!(got[0].3, "L≔6");
    // No bookmark is left in the document model: the bookmarks are the formulas' marks only.
    assert!(!r.body.iter().any(|b| matches!(&**b, Block::Para(p) if p.objects.iter().any(|o| matches!(o, InlineObject::BookmarkStart { .. } | InlineObject::BookmarkEnd { .. })))));
    // Saved again, still the same.
    assert_eq!(equations(&read(&write(&r).unwrap()).unwrap()).iter().filter(|e| e.0).count(), 2);
}

/// What Word writes back after editing a file with a formula in it: the bookmark renumbered,
/// the equation rewritten. Other bookmarks stay bookmarks.
#[test]
fn a_formula_word_saved_again_is_still_one() {
    let body = r#"<w:p><w:bookmarkStart w:id="7" w:name="_WordKuFormula1"/><m:oMathPara><m:oMath><m:r><m:t>M≔q⋅L</m:t></m:r></m:oMath></m:oMathPara><w:bookmarkEnd w:id="7"/></w:p><w:p><w:bookmarkStart w:id="8" w:name="Hasil"/><w:r><w:t>kept</w:t></w:r><w:bookmarkEnd w:id="8"/></w:p>"#;
    let r = read(&package(body)).unwrap();
    let got = equations(&r);
    assert_eq!(got.len(), 1);
    assert!(got[0].0 && got[0].1, "a display formula: {got:?}");
    let names: Vec<_> = r
        .body
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None })
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| if let InlineObject::BookmarkStart { name } = o { Some(name.clone()) } else { None })
        .collect();
    assert_eq!(names, ["Hasil"]);
}

/// A display equation without the mark, an inline one with it, or one after a mark left open in
/// another paragraph is no formula.
#[test]
fn only_marked_display_equations_are_formulas() {
    let body = r#"<w:p><m:oMathPara><m:oMath><m:r><m:t>x≔1</m:t></m:r></m:oMath></m:oMathPara></w:p><w:p><w:bookmarkStart w:id="1" w:name="_WordKuFormula1"/><m:oMath><m:r><m:t>y</m:t></m:r></m:oMath></w:p><w:p><m:oMathPara><m:oMath><m:r><m:t>z</m:t></m:r></m:oMath></m:oMathPara></w:p>"#;
    let r = read(&package(body)).unwrap();
    assert!(equations(&r).iter().all(|e| !e.0), "{:?}", equations(&r));
}

const NS: &str =
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;
const ROOT_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

fn package(body: &str) -> Vec<u8> {
    let doc = format!(r#"<w:document {NS}><w:body>{body}</w:body></w:document>"#);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", ROOT_RELS.as_bytes()), ("word/document.xml", doc.as_bytes())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A formula's units (upright, literal runs) and the unit chosen for its result come back as they
/// were saved, so they are units again and the choice stays.
#[test]
fn units_and_a_chosen_result_unit_survive_save_and_open() {
    use warkah_doc::math::{MNode, MRun};
    use warkah_doc::math_calc::{CHOSEN_UNIT, is_unit_run, unit_run};
    let nodes = vec![MNode::Run(MRun::new("L=650")), unit_run("cm", true)];
    let mut p = Paragraph::with_text("", CharProps::default());
    let math = Math { formula: true, nodes: nodes.clone(), ..Default::default() };
    p.insert_object(0, InlineObject::Equation { linear: "L=650 cm".into(), display: true, math }, &CharProps::default()).unwrap();
    let mut d = Document::new();
    d.body = vec![Block::Para(p).into()];
    let r = read(&write(&d).unwrap()).unwrap();
    let back = r
        .body
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None })
        .flat_map(|p| p.objects.iter())
        .find_map(|o| match o {
            InlineObject::Equation { math, .. } => Some(math.nodes.clone()),
            _ => None,
        })
        .unwrap();
    let unit = back.iter().find_map(|n| if let MNode::Run(r) = n { is_unit_run(r).then(|| r.text.clone()) } else { None });
    assert_eq!(unit, Some(format!("\u{2009}{CHOSEN_UNIT}cm")), "{back:?}");
}

/// A formula's own decimals and notation are kept in its bookmark's name and read back.
#[test]
fn a_formulas_own_result_settings_survive_save_and_open() {
    use warkah_doc::math::{FormulaFormat, MNode, MRun, Notation};
    let format = FormulaFormat { digits: Some(2), notation: Some(Notation::Engineering) };
    let mut p = Paragraph::with_text("", CharProps::default());
    let math = Math { formula: true, nodes: vec![MNode::Run(MRun::new("a=1"))], format, ..Default::default() };
    p.insert_object(0, InlineObject::Equation { linear: "a=1".into(), display: true, math }, &CharProps::default()).unwrap();
    let mut d = Document::new();
    d.body = vec![Block::Para(p).into()];
    let bytes = write(&d).unwrap();
    let r = read(&bytes).unwrap();
    let back =
        r.body.iter().filter_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None }).flat_map(|p| p.objects.iter()).find_map(|o| match o {
            InlineObject::Equation { math, .. } => Some((math.formula, math.format)),
            _ => None,
        });
    assert_eq!(back, Some((true, format)));
}
