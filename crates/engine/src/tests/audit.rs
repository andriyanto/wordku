//! The engine audit's tests (technical note 72): the commands on a document that holds the newer
//! features (a canvas with symbols, a dimension line and a label, a shape, a connector, a formula)
//! take junk and very large parameters without panicking or stalling, what they change is undone
//! by Undo, and a keystroke in a long document does not read all of its text.

use super::*;
use std::time::Instant;

const MM: f32 = 72.0 / 25.4;

/// A document with the newer features in it, and selections to try the commands from.
fn rich() -> (Session, Vec<crate::Selection>) {
    let mut s = Session::new(crate::sample::sample_document());
    let mut sels = vec![s.sel.clone()];
    let _ = s.run("select.collapse", &json!({"end": true}));
    let _ = s.run("text.newParagraph", &json!({}));
    let _ = s.run("insert.canvasBlock", &json!({"height": 80}));
    sels.push(s.sel.clone());
    if let Some((pos, _, _)) = crate::cmd::canvas::selected_paper(&s) {
        let page = s.layout().object(&pos, 0).map(|o| (o.page, o.rect));
        if let Some((page, f)) = page {
            for (i, kind) in
                ["support.pin", "member.truss", "load.uniform", "section.rebar", "channel.trapezoid", "elec.resistor", "elec.transformer"]
                    .iter()
                    .enumerate()
            {
                let _ = s.run("canvas.symbol", &json!({"kind": kind, "x": f.x + (20.0 + i as f32 * 18.0) * MM, "y": f.y + 30.0 * MM, "page": page}));
            }
            let _ = s.run(
                "canvas.dimension",
                &json!({"x": f.x + 10.0 * MM, "y": f.y + 60.0 * MM, "x1": f.x + 70.0 * MM, "y1": f.y + 60.0 * MM, "page": page}),
            );
            let _ = s.run("canvas.label", &json!({"text": "L = 6 m"}));
            sels.push(s.sel.clone());
            let _ = s.run("select.member", &json!({"index": 0}));
            sels.push(s.sel.clone());
        }
    }
    let _ = s.run("select.collapse", &json!({"end": true}));
    let _ = s.run("insert.shape", &json!({"kind": "rectangle"}));
    sels.push(s.sel.clone());
    let _ = s.run("select.collapse", &json!({"end": true}));
    let _ = s.run("insert.shape", &json!({"kind": "elbowArrowConnector"}));
    sels.push(s.sel.clone());
    let _ = s.run("select.collapse", &json!({"end": true}));
    let _ = s.run("text.newParagraph", &json!({}));
    let _ = s.run("insert.formula", &json!({}));
    let _ = s.run("text.insert", &json!({"text": "a = 5 m"}));
    sels.push(s.sel.clone());
    let _ = s.run("select.collapse", &json!({"end": true}));
    let _ = s.run("text.newParagraph", &json!({}));
    let _ = s.run("insert.table", &json!({"rows": 3, "cols": 3}));
    sels.push(s.sel.clone());
    let _ = s.run("select.all", &json!({}));
    sels.push(s.sel.clone());
    (s, sels)
}

fn big() -> Vec<serde_json::Value> {
    let long = "x".repeat(200_000);
    vec![
        json!({"count": 1e9, "n": 1e9, "copies": 1e9, "level": 1e9, "times": 1e9, "rows": 100000, "cols": 100000, "columns": 100000}),
        json!({"size": 1e9, "width": 1e9, "height": 1e9, "value": 1e9, "step": 1e-9, "every": 1e-9, "scale": 1e9, "zoom": 1e9}),
        json!({"size": 1e-9, "width": 1e-9, "height": 1e-9, "value": 1e-9, "step": 1e9, "every": 1e9, "scale": 1e-9}),
        json!({"text": long, "kind": long, "name": long, "label": long, "unit": long, "linear": long, "style": long}),
        json!({"x": 100, "y": 100, "x1": 1e7, "y1": -1e7, "page": 0, "kind": "member.truss", "width": 1e6, "height": 1e6}),
        json!({"x": 100, "y": 100, "page": 0, "kind": "load.uniform", "width": 1e6, "height": 1}),
        json!({"x": 100, "y": 100, "page": 0, "kind": "hatch.soil", "width": 2000, "height": 2000}),
        json!({"index": 1e9, "to": "front", "direction": "right", "axis": "horizontal", "ends": "tick", "text": "1/0", "water": 1e9, "slope": 1e-9, "top": 1e9, "bottom": 1e9, "bar": 1e-9, "cover": 1e9}),
        json!({"web": 1e9, "flange": 1e9, "wall": 1e9, "top": 100000, "bottom": 100000, "bar": 0.0001, "cover": 0}),
        json!({"text": "((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((("}),
        json!({"text": "a = 10^10^10^10^10; b = 9999999999999999999999999!; c = a^a^a^a"}),
        json!({"decimals": 1e9, "digits": 1e9, "format": "sci", "precision": 1e9, "places": 1e9}),
    ]
}

/// The commands of the newer features (the whole registry takes the same junk on the sample
/// document in `hostile_params_never_panic`; from every selection here it would take minutes).
fn newer(id: &str) -> bool {
    ["canvas.", "formula.", "shape.", "arrange.", "equation."].iter().any(|p| id.starts_with(p))
        || matches!(
            id,
            "select.member"
                | "select.objects"
                | "select.addObject"
                | "insert.shape"
                | "insert.canvasBlock"
                | "insert.formula"
                | "insert.blankPage"
                | "insert.textBox"
        )
        || matches!(id, "text.insert" | "text.backspace" | "text.delete" | "text.newParagraph" | "edit.cut" | "edit.paste" | "edit.copy")
}

/// Junk and very large parameters, from every kind of selection the newer features give: no
/// command panics, and none takes long enough to look like the app has stopped. (The longest
/// seen when this was written was a table of the most rows and columns: 3.5 s.)
#[test]
fn newer_features_take_junk_and_large_parameters() {
    let reg = cmd::registry();
    let (base, sels) = rich();
    assert!(sels.len() >= 8, "the document was built: {} selections", sels.len());
    let (junk, big) = (hostile_junk(), big());
    for spec in reg.all().iter().filter(|spec| newer(spec.id)) {
        for (si, sel) in sels.iter().enumerate() {
            // Every selection gets the large parameters; the junk goes to every other one.
            for p in big.iter().chain(junk.iter().filter(|_| si % 2 == 1)) {
                let mut s = Session::new(base.doc.clone());
                s.sel = sel.clone();
                let started = Instant::now();
                let r = s.run(spec.id, p);
                assert!(!caught_panic(&reg, &r), "{} panicked from selection {si}: {r:?}", spec.id);
                s.clamp_selection();
                let _ = s.layout();
                let took = started.elapsed();
                assert!(
                    took.as_secs() < 30,
                    "{} took {took:?} from selection {si} with {}",
                    spec.id,
                    p.to_string().chars().take(200).collect::<String>()
                );
            }
        }
    }
}

/// What a command changes in the document is one step to undo, and Undo gives the document back
/// as it was, to the last detail. (New envelopes and labels are documents of their own.)
#[test]
fn what_a_command_changes_is_undone_by_undo() {
    let reg = cmd::registry();
    let (base, sels) = rich();
    let json_of = |d: &wordcraft_doc::Document| serde_json::to_string(d).unwrap_or_default();
    let before = json_of(&base.doc);
    let params = [
        json!({}),
        json!({"text": "Hello there"}),
        json!({"value": 2}),
        json!({"kind": "rectangle"}),
        json!({"index": 0, "to": "front", "direction": "right", "axis": "horizontal"}),
    ];
    for spec in reg.all() {
        if reaches_files(spec.id)
            || matches!(spec.id, "edit.undo" | "edit.redo" | "edit.undoTo" | "edit.redoTo" | "edit.repeat" | "mailings.envelopes" | "mailings.labels")
        {
            continue;
        }
        for (si, sel) in sels.iter().enumerate() {
            for p in &params {
                let mut s = Session::new(base.doc.clone());
                s.sel = sel.clone();
                let mark = s.undo_mark();
                if s.run(spec.id, p).is_err() || json_of(&s.doc) == before {
                    continue;
                }
                assert!(s.undo_mark() > mark, "{} changed the document with no undo step (selection {si}, {p})", spec.id);
                let mut steps = 0;
                while s.undo_mark() > mark && steps < 50 && s.undo() {
                    steps += 1;
                }
                assert!(json_of(&s.doc) == before, "Undo after {} does not give the document back (selection {si}, {p})", spec.id);
            }
        }
    }
}

/// A keystroke in a long document does not read the document's whole text. The work after every
/// edit (the connectors that follow their shapes, the formulas to calculate again) looked for
/// drawings and formulas by walking every character of every paragraph: each keystroke cost as
/// much as the document was long. It looks only at the paragraphs that hold an object now.
#[test]
fn a_keystroke_does_not_read_the_whole_document() {
    let line = "A paragraph of a long document, with enough words in it to fill most of a line of the page.";
    let text: String = (0..4000).map(|_| format!("{line}\n")).collect();
    let chars = (text.chars().count()) as u64;
    let mut s = Session::new(wordcraft_doc::Document::from_text(&text));
    let _ = s.layout();
    s.run("select.collapse", &json!({"end": true})).unwrap();
    s.run("text.insert", &json!({"text": "a"})).unwrap();
    for (id, params) in
        [("text.insert", json!({"text": "b"})), ("text.backspace", json!({})), ("text.newParagraph", json!({})), ("format.bold", json!({}))]
    {
        let steps = wordcraft_doc::work::count(|| {
            s.run(id, &params).unwrap();
        });
        assert!(steps < chars / 10, "{id} walked {steps} steps in a document of {chars} characters");
    }
    // And the passes themselves: the paragraphs with objects are found without the others.
    s.run("insert.shape", &json!({"kind": "rectangle"})).unwrap();
    let with: Vec<wordcraft_doc::Path> = s.doc.paras_with_objects(wordcraft_doc::StoryRef::Body).into_iter().map(|(path, _)| path).collect();
    let all = s.doc.para_paths(wordcraft_doc::StoryRef::Body);
    let expected: Vec<wordcraft_doc::Path> =
        all.into_iter().filter(|p| s.doc.para(wordcraft_doc::StoryRef::Body, p).is_some_and(|para| !para.objects.is_empty())).collect();
    assert_eq!(with, expected);
    assert_eq!(with.len(), 1);
}

/// What a keystroke costs in a 4000-paragraph document, printed: run with
/// `cargo test -p wordcraft-engine --lib keystroke_cost -- --ignored --nocapture`. Not a check: a
/// timing depends on the machine.
#[test]
#[ignore = "prints timings; run by hand"]
fn keystroke_cost() {
    let text: String =
        (0..4000).map(|n| format!("Paragraph {n} of a long document, with enough words in it to fill most of a line of the page.\n")).collect();
    let mut s = Session::new(wordcraft_doc::Document::from_text(&text));
    let _ = s.layout();
    s.run("select.collapse", &json!({"end": true})).unwrap();
    for (name, id, params, n, lay) in [
        ("text.insert, the command alone", "text.insert", json!({"text": "a"}), 200, false),
        ("text.insert and the layout", "text.insert", json!({"text": "a"}), 200, true),
        ("text.newParagraph and the layout", "text.newParagraph", json!({}), 50, true),
        ("text.backspace and the layout", "text.backspace", json!({}), 50, true),
        ("format.bold", "format.bold", json!({}), 50, false),
    ] {
        let (mut command, mut layout) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        for _ in 0..n {
            let started = Instant::now();
            s.run(id, &params).unwrap();
            command += started.elapsed();
            if lay {
                let started = Instant::now();
                let _ = s.layout();
                layout += started.elapsed();
            }
        }
        let each = |d: std::time::Duration| d.as_secs_f64() * 1000.0 / n as f64;
        eprintln!("{name}: the command {:.3} ms, the layout {:.3} ms", each(command), each(layout));
    }
}
