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
        [Event::Done { text: "All done".into(), failed: false, session: Some("abc-123".into()) }]
    );
    assert_eq!(
        parse_line(r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in"}"#),
        [Event::Done { text: "Not logged in".into(), failed: true, session: None }]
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
echo '{{"type":"result","subtype":"success","is_error":false,"result":"The title is bold now.","session_id":"s-1"}}'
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

    // Nothing to send is refused, in the conversation.
    app.run("ui.agentSend", json!({"text": "  "})).unwrap();
    step(&mut app);
    assert!(matches!(entries(&app).as_slice(), [Entry::Error(_)]));
    app.agent.act(Action::New);
    step(&mut app);

    let undo_before = app.session.undo_mark();
    app.run("ui.agentSend", json!({"text": "Make the title bold"})).unwrap();
    step(&mut app);
    assert!(busy(&app), "{:?}", entries(&app));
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
    assert!(prompt.contains("- attachments/3-notes.txt"), "{prompt}");
    assert_eq!(entries(&app), [Entry::User("What is in these?\n[Site photo (1).png, notes.txt]".into()), Entry::Agent("Seen.".into())]);
    assert!(attached(&app).is_empty(), "they went with the request");
    assert!(work.join("attachments/1-Site_photo__1_.png").exists(), "and stay for the conversation");
    // A new conversation removes them.
    reset(&mut app);
    assert!(!work.join("attachments").exists());
    let _ = std::fs::remove_dir_all(&dir);
}
