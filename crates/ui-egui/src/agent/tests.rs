use super::*;

/// What Claude Code's stream says, as the pane takes it: the session, the answer as it is
/// written and whole, and the end of the run. Other lines, a subagent's messages and lines that
/// are not JSON say nothing.
#[test]
fn stream_lines_become_events() {
    assert_eq!(parse_line(r#"{"type":"system","subtype":"init","session_id":"abc-123","tools":[]}"#), [Event::Session("abc-123".into())]);
    assert_eq!(
        parse_line(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel"}}}"#),
        [Event::Delta("Hel".into())]
    );
    assert!(
        parse_line(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{"}}}"#)
            .is_empty()
    );
    let message = r#"{"type":"assistant","parent_tool_use_id":null,"message":{"content":[{"type":"text","text":"Hello"},{"type":"tool_use","name":"mcp__wordku__execute","input":{}},{"type":"text","text":"Done"}]}}"#;
    assert_eq!(parse_line(message), [Event::Text("Hello\n\nDone".into())]);
    assert!(parse_line(r#"{"type":"assistant","parent_tool_use_id":"toolu_1","message":{"content":[{"type":"text","text":"inner"}]}}"#).is_empty());
    assert!(parse_line(r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"x","input":{}}]}}"#).is_empty());
    assert_eq!(
        parse_line(r#"{"type":"result","subtype":"success","is_error":false,"result":"All done","session_id":"abc-123"}"#),
        [Event::Done { text: "All done".into(), failed: false, session: Some("abc-123".into()), usage: None }]
    );
    assert_eq!(
        parse_line(r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in"}"#),
        [Event::Done { text: "Not logged in".into(), failed: true, session: None, usage: None }]
    );
    // The tokens the run used, when its last line says so.
    let counted = r#"{"type":"result","subtype":"success","is_error":false,"result":"Done","session_id":"s","total_cost_usd":0.025,"usage":{"input_tokens":7,"cache_creation_input_tokens":3492,"cache_read_input_tokens":35012,"output_tokens":97,"service_tier":"standard"}}"#;
    let used = Usage { input: 7, cache_write: 3492, cache_read: 35012, output: 97 };
    assert_eq!(parse_line(counted), [Event::Done { text: "Done".into(), failed: false, session: Some("s".into()), usage: Some(used) }]);
    assert_eq!((used.input_total(), used.total()), (38511, 38608));
    assert_eq!([grouped(0), grouped(999), grouped(1000), grouped(38608), grouped(1234567)], ["0", "999", "1,000", "38,608", "1,234,567"]);
    assert_eq!(
        parse_line(r#"{"type":"result","is_error":false,"result":"x","usage":{"input_tokens":"many","output_tokens":-3}}"#),
        [Event::Done { text: "x".into(), failed: false, session: None, usage: None }]
    );
    assert!(parse_line(r#"{"type":"user","message":{"content":[]}}"#).is_empty());
    assert!(parse_line("Warning: not json").is_empty());
    assert!(parse_line("").is_empty());
    // A long text is cut at a character boundary.
    assert_eq!(clip("añb", 2), "a");
}

/// A request is sent to the user's Claude Code (here a script that answers as it does), its
/// answer is shown, and what it asks of the document goes through the gate: a look runs at
/// once, a change waits until it is allowed or declined, the pane's own commands are refused,
/// and what one request changed undoes in one step.
// One conversation from its first request to Stop: the steps depend on each other.
#[allow(clippy::cognitive_complexity)]
#[cfg(unix)]
#[test]
fn a_request_is_answered_and_changes_wait_to_be_allowed() {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc::Sender;
    let dir = std::env::temp_dir().join(format!("wordku-agent-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The script: what it was started with, then an answer in Claude Code's format once the
    // test lets it go on.
    let script = dir.join("claude");
    let go = dir.join("go");
    std::fs::write(
        &script,
        format!(
            r#"#!/bin/sh
echo "$@" > '{dir}/args'
cat > '{dir}/prompt'
echo '{{"type":"system","subtype":"init","session_id":"s-1"}}'
echo '{{"type":"stream_event","event":{{"type":"content_block_delta","delta":{{"type":"text_delta","text":"Work"}}}}}}'
while [ ! -e '{go}' ]; do sleep 0.02; done
echo '{{"type":"assistant","parent_tool_use_id":null,"message":{{"content":[{{"type":"text","text":"Working on it."}}]}}}}'
echo '{{"type":"result","subtype":"success","is_error":false,"result":"The title is bold now.","session_id":"s-1","usage":{{"input_tokens":12,"cache_creation_input_tokens":300,"cache_read_input_tokens":4000,"output_tokens":88}}}}'
"#,
            dir = dir.display(),
            go = go.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let requests: std::rc::Rc<std::cell::RefCell<Option<Sender<ControlRequest>>>> = Default::default();
    let keep = requests.clone();
    let services = crate::Services {
        agent_channel: Some(Box::new(move |_| {
            let (tx, rx) = channel();
            *keep.borrow_mut() = Some(tx);
            Some(AgentChannel { port: 45_678, requests: rx })
        })),
        agent_cli: Some(script.clone()),
        agent_dir: Some(dir.join("work")),
        agent_claude: Some(script.clone()),
        ..Default::default()
    };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Title\nBody text")), services);
    let ctx = egui::Context::default();
    let step = |app: &mut WordApp| {
        drain(app, &ctx);
        std::thread::sleep(std::time::Duration::from_millis(15));
    };
    let until = |app: &mut WordApp, what: &dyn Fn(&WordApp) -> bool| {
        for _ in 0..600 {
            step(app);
            if what(app) {
                return;
            }
        }
        panic!("it did not happen: {:?}", entries(app));
    };
    app.agent.act(Action::New);
    step(&mut app);
    assert!(entries(&app).is_empty() && !busy(&app));
    app.agent.signed_in = SignedIn::Yes;

    // Nothing to send is refused, in the conversation.
    app.run("ui.agentSend", json!({"text": "  "})).unwrap();
    step(&mut app);
    assert!(matches!(entries(&app).as_slice(), [Entry::Error(_)]));
    app.agent.act(Action::New);
    step(&mut app);

    let undo_before = app.session.undo_mark();
    // The ribbon's Stop: only while a request is being answered.
    assert!(!crate::widgets::enabled(&app, "ui.agentStop"), "nothing to stop yet");
    app.run("ui.agentSend", json!({"text": "Make the title bold"})).unwrap();
    step(&mut app);
    assert!(busy(&app), "{:?}", entries(&app));
    assert!(crate::widgets::enabled(&app, "ui.agentStop"), "a request is being answered");
    assert_eq!(entries(&app), [Entry::User("Make the title bold".into())]);
    until(&mut app, &|a| a.agent.session.as_deref() == Some("s-1") && a.agent.writing == "Work");
    // It was started as documented, with WordKu's MCP server and nothing in an argument that
    // needs quoting.
    let args = std::fs::read_to_string(dir.join("args")).unwrap();
    for part in [
        "-p",
        "--output-format stream-json",
        "--verbose",
        "--mcp-config",
        "--strict-mcp-config",
        "--allowedTools mcp__wordku",
        "--permission-prompt-tool mcp__wordku__ask_permission",
        "--append-system-prompt-file",
    ] {
        assert!(args.contains(part), "{part} in {args}");
    }
    assert!(!args.contains("--resume"), "a first request continues nothing");
    assert!(!args.contains("--model"), "the model is Claude Code's own choice until one is picked");
    assert_eq!(std::fs::read_to_string(dir.join("prompt")).unwrap(), "Make the title bold");
    let config: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("work").join("mcp.json")).unwrap()).unwrap();
    assert_eq!(config["mcpServers"]["wordku"]["args"], json!(["mcp", "--connect", "127.0.0.1:45678"]));
    assert_eq!(config["mcpServers"]["wordku"]["env"]["WORDCRAFT_CONTROL_REPLY_SECS"], "1800");

    // What it asks of the document, as the MCP server would.
    let tx = requests.borrow().clone().expect("the channel was opened");
    let ask = |method: &str, params: Value| {
        let (request, reply) = ControlRequest::new(method, params);
        tx.send(request).unwrap();
        reply
    };
    // A look runs at once.
    let looked = ask("engine.commands", json!({"search": "home.bold"}));
    step(&mut app);
    assert_eq!(looked.try_recv().unwrap()["ok"], true);
    assert_eq!(waiting(&app), 0);
    // The pane is not the agent's to work.
    let own = ask("engine.execute", json!({"command": "ui.agentAllow", "params": {"all": true}}));
    step(&mut app);
    assert_eq!(own.try_recv().unwrap()["ok"], false);
    // A change waits.
    let select = ask("engine.execute", json!({"command": "select.all", "params": {}}));
    step(&mut app);
    assert_eq!(select.try_recv().unwrap()["ok"], true, "selecting changes nothing: it runs");
    let bold = ask("engine.execute", json!({"command": "format.bold", "params": {}}));
    let typed = ask("engine.execute", json!({"command": "text.insert", "params": {"text": "Replaced"}}));
    step(&mut app);
    assert!(bold.try_recv().is_err() && typed.try_recv().is_err(), "neither ran");
    assert_eq!(waiting(&app), 2);
    assert!(shown(&app), "the pane opens where it is answered");
    assert!(matches!(entries(&app).last(), Some(Entry::Command { allowed: None, .. })));
    let text_before = app.session.doc.plain_text(wordcraft_doc::StoryRef::Body);
    // Allowed: it runs and is answered.
    app.run("ui.agentAllow", json!({})).unwrap();
    step(&mut app);
    assert_eq!(bold.try_recv().unwrap()["ok"], true);
    assert_eq!(waiting(&app), 1);
    // Declined: it does not run, and the agent is told.
    app.run("ui.agentDeny", json!({})).unwrap();
    step(&mut app);
    let declined = typed.try_recv().unwrap();
    assert_eq!(declined["ok"], false);
    assert!(declined["error"].as_str().unwrap().contains("declined"));
    assert_eq!(app.session.doc.plain_text(wordcraft_doc::StoryRef::Body), text_before);
    // A file written, a file opened, the app's own commands: they wait too, changing nothing
    // in the document or not.
    let export = ask("engine.execute", json!({"command": "file.exportPdf", "params": {"path": dir.join("out.pdf")}}));
    step(&mut app);
    assert!(export.try_recv().is_err());
    assert_eq!(waiting(&app), 1);
    app.run("ui.agentDeny", json!({})).unwrap();
    step(&mut app);
    assert!(!dir.join("out.pdf").exists());
    // Allow All: this and what follows in this request.
    let italic = ask("engine.execute", json!({"command": "format.italic", "params": {}}));
    step(&mut app);
    app.run("ui.agentAllow", json!({"all": true})).unwrap();
    step(&mut app);
    assert_eq!(italic.try_recv().unwrap()["ok"], true);
    let underline = ask("engine.execute", json!({"command": "format.underline", "params": {}}));
    step(&mut app);
    assert_eq!(underline.try_recv().unwrap()["ok"], true, "allowed without asking again");
    assert_eq!(waiting(&app), 0);

    // The run ends: its answer is the conversation's last line, once.
    std::fs::write(&go, "").unwrap();
    until(&mut app, &|a| !busy(a));
    let said: Vec<String> = entries(&app)
        .into_iter()
        .filter_map(|e| match e {
            Entry::Agent(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(said, ["Working on it.", "The title is bold now."]);
    // The tokens the request used are the last thing the pane says of it.
    assert_eq!(entries(&app).last(), Some(&Entry::Tokens(Usage { input: 12, cache_write: 300, cache_read: 4000, output: 88 })));
    assert!(app.agent.writing.is_empty());
    // Bold, italic and underline were three commands: one step to undo.
    assert_eq!(app.session.undo_mark(), undo_before + 1);

    // The next request continues the session, and asks again before a change.
    std::fs::remove_file(&go).unwrap();
    // With a model picked for it; a name that is no model is refused.
    assert!(app.run("ui.agentModel", json!({"model": "gpt"})).is_err());
    assert_eq!(app.run("ui.agentModel", json!({"model": "sonnet"})).unwrap()["model"], "sonnet");
    app.run("ui.agentSend", json!({"text": "And now?"})).unwrap();
    until(&mut app, &|_| std::fs::read_to_string(dir.join("prompt")).is_ok_and(|p| p == "And now?"));
    until(&mut app, &|a| a.agent.writing == "Work");
    let args = std::fs::read_to_string(dir.join("args")).unwrap();
    assert!(args.contains("--resume s-1") && args.contains("--model sonnet"), "{args}");
    assert_eq!(app.run("ui.agentModel", json!({"model": "default"})).unwrap()["model"], "");
    let again = ask("engine.execute", json!({"command": "format.bold", "params": {}}));
    step(&mut app);
    assert!(again.try_recv().is_err(), "Allow All ended with its request");
    // Stop: the run is ended and what waits is declined.
    app.run("ui.agentStop", json!({})).unwrap();
    step(&mut app);
    assert!(!busy(&app));
    assert!(!crate::widgets::enabled(&app, "ui.agentStop"), "stopped: nothing to stop");
    assert_eq!(again.try_recv().unwrap()["ok"], false);
    assert_eq!(waiting(&app), 0);
    app.agent.act(Action::New);
    app.agent.act(Action::Show(false));
    step(&mut app);
    assert!(entries(&app).is_empty() && !shown(&app));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files attached to a request are copied into the agent's own folder and named in what Claude
/// Code is sent: a picture as it is, a Word document as its text. Video and sound are refused,
/// as are too many files; a file can be taken off again, and a new conversation removes them.
#[cfg(unix)]
#[test]
fn attached_files_go_with_the_request() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("wordku-agent-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("claude");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\ncat > '{}/prompt'\necho '{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"Seen.\",\"session_id\":\"s-9\"}}'\n",
            dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let work = dir.join("work");
    let services = crate::Services {
        agent_channel: Some(Box::new(|_| {
            let (tx, rx) = channel();
            // Kept open for the test's length.
            std::mem::forget(tx);
            Some(AgentChannel { port: 45_679, requests: rx })
        })),
        agent_cli: Some(script.clone()),
        agent_dir: Some(work.clone()),
        agent_claude: Some(script.clone()),
        // Attach… with no path asks which file.
        pick_open: Some(Box::new({
            let dir = dir.clone();
            move |purpose| (purpose == "agentFile").then(|| dir.join("notes.txt").to_string_lossy().into_owned())
        })),
        ..Default::default()
    };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), services);
    let ctx = egui::Context::default();
    app.agent.signed_in = SignedIn::Yes;
    // The files: a picture, a Word document, a text file, a film.
    let picture = dir.join("Site photo (1).png");
    std::fs::write(&picture, [0x89, b'P', b'N', b'G']).unwrap();
    let document = dir.join("Brief.docx");
    wordcraft_engine::io::save_path(&document, &wordcraft_doc::Document::from_text("The brief's first line")).unwrap();
    std::fs::write(dir.join("notes.txt"), "plain notes").unwrap();
    let film = dir.join("walkthrough.MP4");
    std::fs::write(&film, "x").unwrap();

    let a = attach(&mut app, &picture).unwrap();
    assert_eq!((a.name.as_str(), a.copy.as_str()), ("Site photo (1).png", "attachments/1-Site_photo__1_.png"));
    assert_eq!(std::fs::read(work.join(&a.copy)).unwrap(), [0x89, b'P', b'N', b'G'], "copied as it is");
    let b = attach(&mut app, &document).unwrap();
    assert_eq!(b.copy, "attachments/2-Brief.docx.md");
    assert!(std::fs::read_to_string(work.join(&b.copy)).unwrap().contains("The brief's first line"), "a document goes as its text");
    // A presentation goes as its text too: Claude Code cannot read the file itself.
    let slides = dir.join("Old deck.pptx");
    let deck = json!({"title": "Old deck", "slides": [{"title": "Findings", "points": ["Stunting is down"]}]});
    std::fs::write(&slides, wordcraft_engine::cmd::presentation::create(&deck).unwrap().0).unwrap();
    let c = attach(&mut app, &slides).unwrap();
    assert_eq!(c.copy, "attachments/3-Old_deck.pptx.md");
    assert!(std::fs::read_to_string(work.join(&c.copy)).unwrap().contains("## Slide 2: Findings\n\n- Stunting is down"));
    detach(&mut app, 2);
    let refused = attach(&mut app, &film).unwrap_err();
    assert!(refused.contains("video"), "{refused}");
    assert!(attach(&mut app, &dir.join("missing.pdf")).is_err());
    assert_eq!(attached(&app).len(), 2);
    // Attach… asks which file; a click on a file's name takes it off, copy and all.
    app.run("ui.agentAttach", json!({})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(attached(&app).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Site photo (1).png", "Brief.docx", "notes.txt"]);
    app.run("ui.agentDetach", json!({"index": 1})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(attached(&app).len(), 2);
    assert!(!work.join(&b.copy).exists());
    // No more than ten go with one request.
    for _ in 0..MAX_ATTACHED - 2 {
        attach(&mut app, &picture).unwrap();
    }
    assert!(attach(&mut app, &picture).is_err());
    while attached(&app).len() > 2 {
        detach(&mut app, 2);
    }

    // Sent: the request names the copies, and the conversation the files.
    app.run("ui.agentSend", json!({"text": "What is in these?"})).unwrap();
    for _ in 0..600 {
        drain(&mut app, &ctx);
        if !busy(&app) && entries(&app).len() >= 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let prompt = std::fs::read_to_string(dir.join("prompt")).unwrap();
    assert!(prompt.starts_with("What is in these?\n\nFiles attached to this request"), "{prompt}");
    assert!(prompt.contains("- attachments/1-Site_photo__1_.png (attached as \"Site photo (1).png\")"), "{prompt}");
    assert!(prompt.contains("- attachments/4-notes.txt"), "{prompt}");
    assert_eq!(entries(&app), [Entry::User("What is in these?\n[Site photo (1).png, notes.txt]".into()), Entry::Agent("Seen.".into())]);
    assert!(attached(&app).is_empty(), "they went with the request");
    assert!(work.join("attachments/1-Site_photo__1_.png").exists(), "and stay for the conversation");
    // A new conversation removes them.
    reset(&mut app);
    assert!(!work.join("attachments").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A report the agent writes is typed into the open document a little each frame, as if by
/// hand, and comes out as the same text one command would have put there. A short text goes in
/// at once. The request is answered when all of it is in; Stop ends it where it got to.
#[test]
fn a_long_text_of_the_agents_is_typed_into_the_document() {
    use std::sync::mpsc::Sender;
    let requests: std::rc::Rc<std::cell::RefCell<Option<Sender<ControlRequest>>>> = Default::default();
    let keep = requests.clone();
    let (tx, rx) = channel();
    *keep.borrow_mut() = Some(tx);
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.agent.channel = Some(AgentChannel { port: 1, requests: rx });
    let ctx = egui::Context::default();
    let tx = requests.borrow().clone().unwrap();
    let ask = |command: &str, params: Value| {
        let (request, reply) = ControlRequest::new("engine.execute", json!({"command": command, "params": params}));
        tx.send(request).unwrap();
        reply
    };
    let report = "Monthly Report\nThe works on site went on as planned: the foundation was poured in the first week, and the columns of the ground floor followed.\n\nNext month: the slab. Costs so far are 42 % of the budget — within what was planned.";
    let body = |app: &WordApp| app.session.doc.plain_text(wordcraft_doc::StoryRef::Body);

    // A short text is not typed: it is there as soon as it is allowed.
    let short = ask("text.insert", json!({"text": "Draft. "}));
    drain(&mut app, &ctx);
    app.agent.act(Action::Allow { all: true });
    drain(&mut app, &ctx);
    assert_eq!(short.try_recv().unwrap()["ok"], true);
    assert_eq!(body(&app), "Draft. ");

    // The report: some of it after a frame, the request not yet answered, and nothing else of
    // the agent's runs meanwhile.
    let typed = ask("text.insert", json!({"text": report}));
    let after = ask("format.bold", json!({}));
    drain(&mut app, &ctx);
    let some = body(&app);
    assert!(some.len() > "Draft. ".len() && some.len() < "Draft. ".len() + report.len(), "{some:?}");
    assert!(typed.try_recv().is_err() && after.try_recv().is_err());
    // The user clicks elsewhere while it types: the text goes on where it was.
    let mid = app.session.sel.clone();
    app.session.sel = wordcraft_engine::Selection::caret(app.session.doc.start_of(wordcraft_doc::StoryRef::Body));
    drain(&mut app, &ctx);
    assert_ne!(app.session.sel, mid);
    assert!(body(&app).starts_with("Draft. Monthly Report"), "{:?}", body(&app));
    for _ in 0..200 {
        drain(&mut app, &ctx);
    }
    assert_eq!(typed.try_recv().unwrap()["ok"], true);
    assert!(after.try_recv().is_ok(), "the next request ran once the text was in");
    // The same document as one command makes.
    let mut whole = wordcraft_engine::Session::new(wordcraft_doc::Document::new());
    whole.run("text.insert", &json!({"text": "Draft. "})).unwrap();
    whole.run("text.insert", &json!({"text": report})).unwrap();
    assert_eq!(body(&app), whole.doc.plain_text(wordcraft_doc::StoryRef::Body));
    assert_eq!(app.session.doc.body.len(), whole.doc.body.len(), "the same paragraphs");

    // Stop while a text is typed: it stays as far as it got, and the request is answered.
    let stopped = ask("text.insert", json!({"text": report}));
    drain(&mut app, &ctx);
    let before = body(&app).len();
    stop(&mut app);
    assert_eq!(stopped.try_recv().unwrap()["ok"], false);
    drain(&mut app, &ctx);
    assert_eq!(body(&app).len(), before, "nothing more is typed");
}

/// In the box, Enter sends what is written and Shift+Enter starts a new line under the caret.
/// A picture attached to the request is shown small; another file as a tile with its kind.
#[test]
fn enter_sends_and_shift_enter_starts_a_line() {
    use egui_kittest::kittest::Queryable;
    let dir = std::env::temp_dir().join(format!("wordku-agent-box-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let picture = dir.join("plan.png");
    image::RgbaImage::from_pixel(40, 20, image::Rgba([200, 30, 30, 255])).save(&picture).unwrap();
    std::fs::write(dir.join("notes.txt"), "notes").unwrap();
    let services = crate::Services { agent_dir: Some(dir.join("work")), agent_claude: Some(picture.clone()), ..Default::default() };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), services);
    app.ui.language = "en".into();
    app.agent.signed_in = SignedIn::Yes;
    let shown = attach(&mut app, &picture).unwrap();
    let plain = attach(&mut app, &dir.join("notes.txt")).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(340.0, 700.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| pane(app, ui), app);
    h.run_steps(3);
    // The files' tiles: a picture for the picture, none for the text file.
    assert!(h.state().agent.thumbs.get(&shown.copy).is_some_and(Option::is_some), "the picture is shown small");
    assert!(h.state().agent.thumbs.get(&plain.copy).is_some_and(Option::is_none), "a text file has no picture");
    assert!(h.query_by_label("Remove plan.png").is_some() && h.query_by_label("Remove notes.txt").is_some());

    h.get_by_role(egui::accesskit::Role::MultilineTextInput).focus();
    h.run_steps(2);
    let key = |h: &mut egui_kittest::Harness<'static, WordApp>, shift: bool| {
        let modifiers = egui::Modifiers { shift, ..Default::default() };
        for pressed in [true, false] {
            h.event(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers });
        }
        h.run_steps(2);
    };
    h.event(egui::Event::Text("First line".into()));
    h.run_steps(2);
    key(&mut h, true);
    h.event(egui::Event::Text("second".into()));
    h.run_steps(2);
    assert_eq!(h.state().agent.prompt, "First line\nsecond", "Shift+Enter started a line");
    assert!(h.state().agent.actions.is_empty(), "and sent nothing");
    key(&mut h, false);
    assert_eq!(h.state().agent.actions, [Action::Send("First line\nsecond".into())], "Enter sent it");
    assert_eq!(h.state().agent.prompt, "", "and the box is empty again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// After Sign In… the pane sees by itself that Claude Code got signed in (in its terminal and
/// the browser, out of WordKu's sight): no click on Check is needed for Sign Out to show. It
/// stops looking once it is signed in.
#[cfg(unix)]
#[test]
fn the_pane_sees_a_sign_in_without_being_asked() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("wordku-agent-signin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Claude Code as it answers `auth status`: signed out until the sign-in is done.
    let script = dir.join("claude");
    let done = dir.join("signed-in");
    std::fs::write(
        &script,
        format!("#!/bin/sh\nif [ -e '{}' ]; then echo '{{\"loggedIn\": true}}'; else echo '{{\"loggedIn\": false}}'; exit 1; fi\n", done.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let services = crate::Services { agent_claude: Some(script.clone()), agent_dir: Some(dir.join("work")), ..Default::default() };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), services);
    let ctx = egui::Context::default();
    let settle = |app: &mut WordApp, what: SignedIn| {
        for _ in 0..400 {
            drain(app, &ctx);
            if app.agent.signed_in == what && app.agent.checking.is_none() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    };
    // The pane is opened: not signed in.
    app.agent.act(Action::Show(true));
    assert!(settle(&mut app, SignedIn::No));
    // Without Sign In…, nothing looks again: the state stays as it was found.
    std::fs::write(&done, "").unwrap();
    for _ in 0..150 {
        drain(&mut app, &ctx);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(app.agent.signed_in, SignedIn::No, "nothing looked again by itself");
    std::fs::remove_file(&done).unwrap();
    // Sign In… was pressed; the sign-in is finished elsewhere a moment later.
    watch_sign_in(&mut app);
    assert!(settle(&mut app, SignedIn::No));
    assert!(app.agent.watching.is_some(), "still looking");
    std::fs::write(&done, "").unwrap();
    assert!(settle(&mut app, SignedIn::Yes), "the pane saw the sign-in by itself");
    drain(&mut app, &ctx);
    assert!(app.agent.watching.is_none(), "and stopped looking");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The ribbon's Sign In… and Sign Out are a switch: one of the two can be pressed, by whether
/// Claude Code is signed in. The AI Agent tab finds that out by itself, without the pane being
/// opened, and the buttons change places after a sign-out.
#[cfg(unix)]
#[test]
fn sign_in_and_sign_out_are_a_switch_on_the_ribbon() {
    use crate::widgets::enabled;
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("wordku-agent-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Claude Code: signed in while the file is there; `auth logout` removes it.
    let script = dir.join("claude");
    let account = dir.join("signed-in");
    std::fs::write(&account, "").unwrap();
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nif [ \"$2\" = logout ]; then rm -f '{a}'; exit 0; fi\nif [ -e '{a}' ]; then echo '{{\"loggedIn\": true}}'; else echo '{{\"loggedIn\": false}}'; exit 1; fi\n",
            a = account.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let services = crate::Services { agent_claude: Some(script.clone()), agent_dir: Some(dir.join("work")), ..Default::default() };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), services);
    let ctx = egui::Context::default();
    let settle = |app: &mut WordApp, what: SignedIn| {
        for _ in 0..400 {
            drain(app, &ctx);
            if app.agent.signed_in == what && app.agent.checking.is_none() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    };
    let switch = |app: &WordApp| (enabled(app, "ui.agentSignIn"), enabled(app, "ui.agentSignOut"));
    // Not known yet: a sign-in can be started, there is nothing to sign out of.
    assert_eq!(switch(&app), (true, false));
    // The tab is shown: it looks, once, and finds the sign-in.
    look_for_ribbon(&mut app, &ctx);
    assert!(settle(&mut app, SignedIn::Yes), "the tab found the sign-in");
    assert_eq!(switch(&app), (false, true), "signed in: only Sign Out");
    look_for_ribbon(&mut app, &ctx);
    assert!(app.agent.checking.is_none(), "it looks once");
    // Sign Out: the switch turns.
    app.run("ui.agentSignOut", json!({})).unwrap();
    assert!(settle(&mut app, SignedIn::No), "signed out");
    assert_eq!(switch(&app), (true, false), "signed out: only Sign In…");
    // The other buttons of the tab do not depend on any of this.
    assert!(enabled(&app, "ui.agentPane") && enabled(&app, "ui.agentNew"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Until there is an account to answer with, the pane has no box to write in: it says that a
/// sign-in or an API key is needed and offers both. A pasted key is kept in a file only the
/// user reads and handed to Claude Code with each request; removing it closes the pane's box
/// again. A text that is no key is refused, and nothing is sent without an account.
#[cfg(unix)]
#[test]
fn the_pane_asks_for_an_account_before_it_offers_the_box() {
    use egui_kittest::kittest::Queryable;
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("wordku-agent-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Claude Code: says which key it was given, then answers.
    let script = dir.join("claude");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s' \"$ANTHROPIC_API_KEY\" > '{}/key'\ncat > /dev/null\necho '{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"Hello.\"}}'\n",
            dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let work = dir.join("work");
    let services = crate::Services {
        agent_channel: Some(Box::new(|_| {
            let (tx, rx) = channel();
            std::mem::forget(tx);
            Some(AgentChannel { port: 45_680, requests: rx })
        })),
        agent_cli: Some(script.clone()),
        agent_dir: Some(work.clone()),
        agent_claude: Some(script.clone()),
        ..Default::default()
    };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), services);
    app.ui.language = "en".into();
    app.agent.signed_in = SignedIn::No;
    // This test's own account only: not one the machine's environment may carry.
    if OWN_ACCOUNT.iter().any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty())) {
        return;
    }
    assert!(!ready(&app));
    let ctx = egui::Context::default();
    // Nothing is sent without an account.
    assert!(send(&mut app, &ctx, "Hello").unwrap_err().contains("API key"));
    // A text that is no key is refused; nothing is written.
    assert!(app.run("ui.agentKey", json!({"key": "not a key"})).is_err());
    assert!(!work.join("api-key").exists());

    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(340.0, 700.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| pane(app, ui), app);
    h.run_steps(3);
    assert!(h.query_by_label("Sign in or add an API key to use the agent.").is_some());
    assert!(h.query_by_label("Sign In…").is_some() && h.query_by_label("Save Key").is_some());
    assert!(h.query_by_role(egui::accesskit::Role::MultilineTextInput).is_none(), "no box to write in yet");
    assert!(h.query_by_label("Send").is_none() && h.query_by_label("Add a file").is_none());

    // The key is pasted and saved.
    let key = "sk-ant-test-0123456789abcdefghijklmnopqrstuvwxyz";
    h.state_mut().agent.key_field = format!("  {key}\n");
    h.run_steps(2);
    h.get_by_label("Save Key").click();
    h.run_steps(3);
    assert!(ready(h.state()) && has_api_key(h.state()));
    assert_eq!(h.state().agent.key_field, "", "the field does not keep it");
    assert_eq!(std::fs::read_to_string(work.join("api-key")).unwrap(), key);
    assert_eq!(std::fs::metadata(work.join("api-key")).unwrap().permissions().mode() & 0o777, 0o600, "for the user alone");
    // Now the box is there, and the pane says whose account answers.
    assert!(h.query_by_role(egui::accesskit::Role::MultilineTextInput).is_some());
    assert!(h.query_by_label("Using your API key").is_some() && h.query_by_label("Remove Key").is_some());
    assert!(h.query_by_label("Sign in or add an API key to use the agent.").is_none());

    // A request goes to Claude Code with the key in its environment, and nowhere in the pane.
    h.state_mut().run("ui.agentSend", json!({"text": "Hello"})).unwrap();
    for _ in 0..600 {
        drain(h.state_mut(), &ctx);
        if !busy(h.state()) && entries(h.state()).len() >= 2 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    assert_eq!(std::fs::read_to_string(dir.join("key")).unwrap(), key);
    assert_eq!(entries(h.state()), [Entry::User("Hello".into()), Entry::Agent("Hello.".into())]);
    assert!(!format!("{:?}", entries(h.state())).contains(key));

    // The answer can be reported: WordKu's discussions open, with nothing of the conversation.
    h.run_steps(2);
    h.get_by_label("Report an Answer…").click();
    h.step();
    assert_eq!(h.state().canvas.open_url.as_deref(), Some(crate::DISCUSSIONS_URL));

    // Removed: the pane asks for an account again.
    h.get_by_label("Remove Key").click();
    h.run_steps(3);
    assert!(!work.join("api-key").exists() && !ready(h.state()));
    assert!(h.query_by_role(egui::accesskit::Role::MultilineTextInput).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// While the agent types, the page it writes on is the page that shows: the view goes down the
/// pages with its caret, and the line being written stays in the upper part of the window, with
/// the page below it in sight, not at the window's lower edge.
#[test]
fn the_page_follows_the_agent_as_it_types() {
    let (tx, rx) = channel();
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.ui.language = "en".into();
    app.agent.channel = Some(AgentChannel { port: 1, requests: rx });
    app.agent.allow_all = true;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1100.0, 1000.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    assert!(h.state().canvas.scroll_offset.y < 1.0);
    let report: String = (1..=150).map(|n| format!("Line {n} of the report the agent writes.\n")).collect();
    let (request, reply) = ControlRequest::new("engine.execute", json!({"command": "text.insert", "params": {"text": report}}));
    tx.send(request).unwrap();
    // How far the caret is from the lower edge of the pages' area, each frame.
    let room_below = |app: &mut WordApp| {
        let area = app.canvas.canvas_rect.unwrap();
        let (at, height) = crate::canvas::caret_screen(app).unwrap();
        (area.bottom() - (at.y + height), area.height())
    };
    // The frames in which the line being written sat low in the window although the view could
    // still go down (at the end of the document's last page it cannot).
    let (mut seen, mut low) = (Vec::new(), 0);
    for _ in 0..3000 {
        h.step();
        let (offset, most) = (h.state().canvas.scroll_offset.y, h.state().canvas.scroll_max.y);
        seen.push(offset);
        let (room, area) = room_below(h.state_mut());
        if room < area * 0.2 && offset < most - 1.0 {
            low += 1;
        }
        if reply.try_recv().is_ok() {
            break;
        }
    }
    h.run_steps(4);
    let pages = h.state_mut().session.layout().pages.len();
    assert!(pages >= 3, "the report runs over several pages");
    let end = h.state().canvas.scroll_offset.y;
    assert!(end > 1500.0, "the view went down the pages with the text: {end}");
    // It went there with the caret, not in one jump at the end.
    let half = seen.get(seen.len() / 2).copied().unwrap_or_default();
    assert!(half > 300.0 && half < end - 300.0, "half way through the view was half way down: {half} of {end}");
    // And the line being written did not sit at the lower edge: but for the frame in which it
    // starts a page, a good part of the page showed below it.
    assert!(low <= pages, "{low} frames of {} with the line at the lower edge", seen.len());
}

/// Claude Code asks leave for a tool of its own. A web search and a web page wait in the pane
/// like a change to the document, and are allowed or declined there; "Allow All" on one covers
/// the web for that request and not the document, and the other way round; every other tool is
/// declined at once without asking.
#[test]
fn a_web_search_waits_in_the_pane_for_the_user() {
    let (tx, rx) = channel();
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.agent.channel = Some(AgentChannel { port: 1, requests: rx });
    let ctx = egui::Context::default();
    let ask = |tool: &str, input: Value| {
        let (request, reply) = ControlRequest::new(PERMISSION, json!({"tool": tool, "input": input}));
        tx.send(request).unwrap();
        reply
    };
    let allowed = |v: Value| v["result"]["allow"].as_bool();
    // The shell and files on disk: declined without a prompt.
    for tool in ["Bash", "Write", "Edit", "Read", ""] {
        let reply = ask(tool, json!({"command": "rm -rf /"}));
        drain(&mut app, &ctx);
        let said = reply.try_recv().unwrap();
        assert_eq!(allowed(said.clone()), Some(false), "{tool}");
        assert!(said["result"]["message"].as_str().unwrap().contains("not available"), "{said}");
    }
    assert!(app.agent.waiting.is_empty() && entries(&app).is_empty() && !app.agent.open);
    // A search waits, with what is searched for shown.
    let search = ask("WebSearch", json!({"query": "harga besi beton 2026"}));
    drain(&mut app, &ctx);
    assert!(search.try_recv().is_err(), "nothing is allowed before the user says so");
    assert_eq!(entries(&app), [Entry::Command { label: "Search the Web".into(), detail: "harga besi beton 2026".into(), allowed: None }]);
    assert!(app.agent.open && waiting(&app) == 1);
    app.run("ui.agentAllow", json!({})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(allowed(search.try_recv().unwrap()), Some(true));
    // Allowing one is not allowing the next: a page waits again, and is declined.
    let page = ask("WebFetch", json!({"url": "https://example.org/harga", "prompt": "the price"}));
    drain(&mut app, &ctx);
    assert!(page.try_recv().is_err());
    assert_eq!(
        entries(&app).last(),
        Some(&Entry::Command { label: "Read a Web Page".into(), detail: "https://example.org/harga".into(), allowed: None })
    );
    app.run("ui.agentDeny", json!({})).unwrap();
    drain(&mut app, &ctx);
    let said = page.try_recv().unwrap();
    assert_eq!((allowed(said.clone()), said["result"]["message"].as_str()), (Some(false), Some("the user declined this; do not ask for it again")));
    // "Allow All" on a search: the searches and pages that wait and those that come, but not a
    // change to the document.
    let first = ask("WebSearch", json!({"query": "satu"}));
    let (change, changed) = ControlRequest::new("engine.execute", json!({"command": "text.insert", "params": {"text": "x"}}));
    tx.send(change).unwrap();
    let second = ask("WebFetch", json!({"url": "https://example.org/dua"}));
    drain(&mut app, &ctx);
    assert_eq!(waiting(&app), 3);
    app.run("ui.agentAllow", json!({"all": true})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(allowed(first.try_recv().unwrap()), Some(true));
    assert!(changed.try_recv().is_err() && second.try_recv().is_err(), "the change to the document still waits, and what is behind it");
    assert_eq!(waiting(&app), 2);
    // Allow the change alone: the page behind it is covered by the web's "Allow All".
    app.run("ui.agentAllow", json!({})).unwrap();
    drain(&mut app, &ctx);
    assert!(changed.try_recv().unwrap()["ok"].as_bool().unwrap());
    assert_eq!(app.session.doc.plain_text(wordcraft_doc::StoryRef::Body).trim(), "x");
    assert_eq!(allowed(second.try_recv().unwrap()), Some(true), "the page that waited behind the change");
    assert_eq!(waiting(&app), 0);
    let third = ask("WebSearch", json!({"query": "tiga"}));
    drain(&mut app, &ctx);
    assert_eq!(allowed(third.try_recv().unwrap()), Some(true), "a later search of the same request is not asked again");
    assert!(app.agent.allow_web && !app.agent.allow_all);
    // "Allow All" on a change to the document does not cover the web, either.
    app.agent.allow_web = false;
    let (change, changed) = ControlRequest::new("engine.execute", json!({"command": "text.insert", "params": {"text": "y"}}));
    tx.send(change).unwrap();
    let fourth = ask("WebSearch", json!({"query": "empat"}));
    drain(&mut app, &ctx);
    app.run("ui.agentAllow", json!({"all": true})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(waiting(&app), 1, "{:?}", entries(&app));
    assert!(fourth.try_recv().is_err(), "the search still waits");
    assert!(changed.try_recv().is_ok(), "the change was made");
    // Stop: what waits is answered as stopped, and the next request starts with no leave.
    app.run("ui.agentStop", json!({})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(fourth.try_recv().unwrap()["ok"], false);
    assert_eq!(waiting(&app), 0);
}

/// The user scrolls back up while the agent types: the page stays where they put it. It was
/// pulled back down to the agent's line in the very next frame, against the wheel, for as long
/// as the agent wrote. The next request sent follows the agent again.
#[test]
fn the_page_stays_where_the_user_scrolled_it_while_the_agent_types() {
    let (tx, rx) = channel();
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    app.ui.language = "en".into();
    app.agent.channel = Some(AgentChannel { port: 1, requests: rx });
    app.agent.allow_all = true;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1100.0, 1000.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(4);
    let report: String = (1..=150).map(|n| format!("Line {n} of the report the agent writes.\n")).collect();
    let (request, reply) = ControlRequest::new("engine.execute", json!({"command": "text.insert", "params": {"text": report}}));
    tx.send(request).unwrap();
    // The agent types until the view has gone well down the first page.
    for _ in 0..3000 {
        h.step();
        if h.state().canvas.scroll_offset.y > 600.0 {
            break;
        }
    }
    let followed = h.state().canvas.scroll_offset.y;
    assert!(followed > 600.0, "the view went down with the agent: {followed}");
    assert!(reply.try_recv().is_err(), "the agent is still typing");
    // The user turns the wheel up, over the page.
    let over_page = h.state().canvas.canvas_rect.unwrap().center();
    h.event(egui::Event::PointerMoved(over_page));
    h.step();
    for _ in 0..6 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 3.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        h.step();
    }
    h.run_steps(30);
    let put = h.state().canvas.scroll_offset.y;
    assert!(put < followed - 100.0, "the wheel moved the page up: {followed} -> {put}");
    // The agent goes on typing to the end; the page stays where the user put it.
    let mut most = put;
    let mut done = false;
    for _ in 0..3000 {
        h.step();
        most = most.max(h.state().canvas.scroll_offset.y);
        if reply.try_recv().is_ok() {
            done = true;
            break;
        }
    }
    h.run_steps(4);
    assert!(done, "the agent typed all of it");
    assert!(h.state_mut().session.layout().pages.len() >= 3);
    most = most.max(h.state().canvas.scroll_offset.y);
    assert!(most <= put + 1.0, "the page stayed where the user scrolled it: {put}, then {most}");
    // A new request is followed again.
    assert!(h.state().canvas.follow_paused);
    h.state_mut().agent.signed_in = SignedIn::Yes;
    let _ = send(h.state_mut(), &egui::Context::default(), "Go on");
    assert!(!h.state().canvas.follow_paused, "the next request goes along with the agent again");
}

/// The pane says what a finished request used, under its answer: the total, and the input and
/// the output apart. (Claude Code here is a path nothing runs: the pane is only drawn.)
#[test]
fn the_pane_shows_the_tokens_a_request_used() {
    use egui_kittest::kittest::Queryable;
    let services = crate::Services { agent_claude: std::env::current_exe().ok(), ..Default::default() };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), services);
    app.ui.language = "en".into();
    app.agent.signed_in = SignedIn::Yes;
    app.agent.say(Entry::User("Write the report".into()));
    app.agent.say(Entry::Agent("The report is written.".into()));
    app.agent.say(Entry::Tokens(Usage { input: 7, cache_write: 3492, cache_read: 35012, output: 97 }));
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(340.0, 700.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| pane(app, ui), app);
    h.run_steps(3);
    assert!(h.query_by_label("The report is written.").is_some());
    assert!(h.query_by_label("Tokens used: 38,608 (input 38,511, output 97)").is_some(), "the pane says what the request used");
}

/// A presentation the agent makes is given to the user in the pane without asking first: the
/// document is not touched and nothing is written until they save it, where they say. Open saves
/// a file that was not saved yet, then opens it. With a path of its own the agent has to ask.
// One file from its making to its opening: the steps depend on each other.
#[allow(clippy::cognitive_complexity)]
#[test]
fn a_presentation_is_given_to_the_user_to_save_and_open() {
    let dir = std::env::temp_dir().join(format!("wordku-agent-slides-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let opened: std::rc::Rc<std::cell::RefCell<Vec<PathBuf>>> = Default::default();
    let picked: std::rc::Rc<std::cell::RefCell<Option<PathBuf>>> = Default::default();
    let services = crate::Services {
        pick_save: Some(Box::new({
            let picked = picked.clone();
            move |name| {
                assert_eq!(name, "Laporan 2025 akhir.pptx", "a name every system takes");
                picked.borrow().as_ref().map(|p| p.to_string_lossy().into_owned())
            }
        })),
        open_file: Some(Box::new({
            let opened = opened.clone();
            move |path| {
                opened.borrow_mut().push(path.to_path_buf());
                Ok(())
            }
        })),
        ..Default::default()
    };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Body")), services);
    let ctx = egui::Context::default();
    let (tx, rx) = channel();
    app.agent.channel = Some(AgentChannel { port: 1, requests: rx });
    let mark = app.session.undo_mark();
    let ask = |deck: Value| {
        let (request, reply) = ControlRequest::new("engine.execute", json!({"command": "presentation.create", "params": deck}));
        tx.send(request).unwrap();
        reply
    };
    let deck = json!({"title": "Laporan 2025: akhir?", "slides": [{"title": "Satu", "points": ["a"]}]});

    // What is wrong with it goes back to the agent, and the user sees nothing of it.
    let reply = ask(json!({"title": "x", "slides": []}));
    drain(&mut app, &ctx);
    let said = reply.try_recv().unwrap();
    assert!(said["ok"] == false && said["error"].as_str().unwrap().contains("no slides"), "{said}");
    assert!(entries(&app).is_empty());

    let reply = ask(deck.clone());
    drain(&mut app, &ctx);
    let said = reply.try_recv().unwrap();
    assert_eq!((&said["ok"], &said["result"]["slides"]), (&json!(true), &json!(2)), "{said}");
    assert!(waiting(&app) == 0 && shown(&app), "it did not ask, and the pane shows it");
    let file = |app: &WordApp| match entries(app).as_slice() {
        [Entry::File(m), ..] => m.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!((file(&app).slides, file(&app).saved), (2, None));
    assert_eq!(app.session.undo_mark(), mark, "the document is as it was");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "nothing is written yet");
    let id = file(&app).id;

    // Save As…, cancelled: nothing. Then to a name typed without an extension.
    app.run("ui.agentSaveFile", json!({"id": id})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(file(&app).saved, None);
    *picked.borrow_mut() = Some(dir.join("slides"));
    app.run("ui.agentOpenFile", json!({"id": id})).unwrap();
    drain(&mut app, &ctx);
    let saved = dir.join("slides.pptx");
    assert_eq!(file(&app).saved.as_ref(), Some(&saved));
    assert_eq!(opened.borrow().as_slice(), std::slice::from_ref(&saved), "saved, then opened");
    let text = wordcraft_engine::cmd::presentation::text(&std::fs::read(&saved).unwrap()).unwrap();
    assert!(text.contains("## Slide 2: Satu\n\n- a"), "{text}");

    // Saved already: Open opens that file, with what was changed in it, and does not ask again.
    std::fs::write(&saved, "changed in the other program").unwrap();
    *picked.borrow_mut() = None;
    app.run("ui.agentOpenFile", json!({"id": id})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(opened.borrow().len(), 2);
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), "changed in the other program");
    // The name typed without its extension does not take a file the dialog did not ask about.
    app.run("ui.agentSaveFile", json!({"id": id, "path": dir.join("slides")})).unwrap();
    drain(&mut app, &ctx);
    assert!(matches!(entries(&app).last(), Some(Entry::Error(e)) if e.contains("already exists")), "{:?}", entries(&app));
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), "changed in the other program");
    assert!(app.run("ui.agentSaveFile", json!({"id": 99})).is_err());

    // The same slides as a PDF, beside it.
    app.run("ui.agentSaveFile", json!({"id": id, "path": dir.join("slides"), "format": "pdf"})).unwrap();
    drain(&mut app, &ctx);
    assert_eq!((file(&app).saved.as_ref(), file(&app).saved_pdf), (Some(&saved), Some(dir.join("slides.pdf"))));
    assert!(std::fs::read(dir.join("slides.pdf")).unwrap().starts_with(b"%PDF-"));

    // A path of the agent's own choosing is a file written outside: it waits for the user.
    let mut elsewhere = deck;
    elsewhere["path"] = json!(dir.join("agent.pptx"));
    let reply = ask(elsewhere);
    drain(&mut app, &ctx);
    assert_eq!(waiting(&app), 1);
    assert!(reply.try_recv().is_err() && !dir.join("agent.pptx").exists());
    answer(&mut app, &ctx, false, false);
    assert!(!dir.join("agent.pptx").exists());
    // The agent does not save for the user.
    let (request, reply) = ControlRequest::new("ui.agentSaveFile", json!({"id": id, "path": dir.join("agent.pptx")}));
    tx.send(request).unwrap();
    drain(&mut app, &ctx);
    assert_eq!(reply.try_recv().unwrap()["ok"], false);
    drain(&mut app, &ctx);
    assert!(!dir.join("agent.pptx").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The pane shows a file the agent made, with its buttons, and where it was saved.
#[test]
fn the_pane_shows_a_file_the_agent_made() {
    use egui_kittest::kittest::Queryable;
    let services = crate::Services { agent_claude: std::env::current_exe().ok(), pick_save: Some(Box::new(|_| None)), ..Default::default() };
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), services);
    app.ui.language = "en".into();
    app.agent.signed_in = SignedIn::Yes;
    app.agent.say(Entry::User("Buat slide dari laporan ini".into()));
    let made = make_presentation(&mut app, &json!({"title": "Laporan Kesehatan", "slides": [{"title": "Satu"}, {"title": "Dua"}]}));
    assert_eq!(made["ok"], true);
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(340.0, 700.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| pane(app, ui), app);
    h.run_steps(3);
    // Its slides can be looked through.
    assert!(h.query_by_label("Slide 1 of 3").is_some() && h.query_by_label("1 / 3").is_some());
    h.get_by_label("›").click();
    h.run_steps(3);
    assert!(h.query_by_label("Slide 2 of 3").is_some());
    h.get_by_label("Slide Show").click();
    h.run_steps(2);
    assert!(show::presenting(h.state()));
    show::end(h.state_mut());
    assert!(h.query_by_label("Laporan Kesehatan.pptx").is_some());
    assert!(h.query_by_label("PowerPoint presentation, 3 slides").is_some());
    assert!(h.query_by_label("Save As…").is_some());
    h.get_by_label("Open").click();
    h.run_steps(3);
    assert!(h.state().agent.actions.is_empty(), "not saved yet: it asks where, and was cancelled");
    for e in &mut h.state_mut().agent.entries {
        if let Entry::File(m) = e {
            m.saved = Some(PathBuf::from("/tmp/Laporan Kesehatan.pptx"));
        }
    }
    h.run_steps(3);
    assert!(h.query_by_label_contains("Saved to").is_some());
}

/// The status bar's Slide Show is there once the window's agent has made a presentation. The
/// show takes the whole window, from the slide the pane shows; keys and clicks go through it to
/// a black end and out, and the document has the window again as it was.
// One show from the button to its end: the steps depend on each other.
#[allow(clippy::cognitive_complexity)]
#[test]
fn a_presentation_is_shown_over_the_whole_screen() {
    use egui_kittest::kittest::Queryable;
    let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Body")), crate::Services::default());
    app.ui.language = "en".into();
    assert!(app.run("ui.agentSlideShow", json!({})).is_err(), "nothing to show yet");
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    h.run_steps(5);
    assert!(h.query_by_label("Focus").is_some() && h.query_by_label("Slide Show").is_none());
    let deck = json!({"title": "Laporan", "slides": [{"title": "Satu", "points": ["a"]}, {"title": "Dua"}]});
    assert_eq!(make_presentation(h.state_mut(), &deck)["ok"], true);
    h.state_mut().agent.open = false;
    h.run_steps(3);
    let before = h.state().session.rev();
    h.get_by_label("Slide Show").click();
    h.run_steps(3);
    assert!(h.query_by_label("Slide 1 of 3").is_some());
    assert!(h.query_by_label("Focus").is_none(), "only the slide");
    let press = |h: &mut egui_kittest::Harness<'static, WordApp>, key: egui::Key| {
        for pressed in [true, false] {
            h.event(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE });
        }
        h.run_steps(3);
    };
    for (key, slide) in [
        (egui::Key::ArrowRight, 2),
        (egui::Key::Space, 3),
        (egui::Key::ArrowLeft, 2),
        (egui::Key::End, 3),
        (egui::Key::Home, 1),
        (egui::Key::Backspace, 1),
    ] {
        press(&mut h, key);
        assert!(h.query_by_label(&format!("Slide {slide} of 3")).is_some(), "{key:?}");
    }
    // Past the last slide the screen is black, and then the document is back.
    press(&mut h, egui::Key::End);
    press(&mut h, egui::Key::Enter);
    assert!(show::presenting(h.state()));
    press(&mut h, egui::Key::Enter);
    assert!(!show::presenting(h.state()) && h.query_by_label("Focus").is_some());
    // Escape ends it wherever it is, and none of the keys reached the document.
    h.state_mut().run("ui.agentSlideShow", json!({"slide": 2})).unwrap();
    h.run_steps(2);
    assert!(h.query_by_label("Slide 2 of 3").is_some());
    press(&mut h, egui::Key::Escape);
    assert!(!show::presenting(h.state()));
    assert_eq!(h.state().session.rev(), before);
}
