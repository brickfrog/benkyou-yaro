//! Card emission contracts, and where a push goes.
//!
//! Three things are load-bearing. Note identity must not depend on card text. Code
//! content must survive into the card. `--push` must write to the collection the caller
//! named, not to whatever is listening on this machine.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;

use benkyou::anki::*;
use serde_json::{json, Value};

fn card(concept: &str, role: Role, front: &str, back: &str) -> Card {
    Card {
        concept_id: concept.into(),
        role,
        front: front.into(),
        back: back.into(),
        example: None,
        tags: vec![],
    }
}

/// Editing a card's text must not change its identity. Otherwise the regenerated note
/// lands as a new note and its review history is discarded.
#[test]
fn note_identity_survives_an_edit_to_the_card_text() {
    let before = card(
        "pandas_groupby",
        Role::Definition,
        "What is groupby?",
        "Splits.",
    );
    let after = card(
        "pandas_groupby",
        Role::Definition,
        "What does DataFrame.groupby do?",
        "Split-apply-combine, returning a GroupBy object.",
    );

    let g1 = note_guid(&before.concept_id, before.role);
    let g2 = note_guid(&after.concept_id, after.role);
    assert_eq!(g1, g2, "a rewritten card is the same note");

    assert_eq!(
        before.to_note("d").fields["BenkyouGuid"],
        after.to_note("d").fields["BenkyouGuid"]
    );
}

/// Different roles on one concept, and one role across concepts, are distinct notes.
#[test]
fn identity_separates_roles_and_concepts() {
    let roles = [
        Role::Definition,
        Role::Application,
        Role::Contrast,
        Role::Cloze,
    ];
    let mut seen = std::collections::BTreeSet::new();
    for concept in ["a", "b"] {
        for role in roles {
            assert!(
                seen.insert(note_guid(concept, role)),
                "collision on {concept}/{role:?}"
            );
        }
    }
    assert_eq!(seen.len(), 8);
}

/// Code must reach the card as markup, or the styling that formats it can never fire.
#[test]
fn code_markup_survives_sanitization() {
    let out = sanitize("Use <code>df.groupby()</code> then <pre>agg()</pre>");
    assert!(out.contains("<code>"), "code tag was escaped: {out}");
    assert!(
        out.contains("</code>"),
        "closing code tag was escaped: {out}"
    );
    assert!(out.contains("<pre>"), "pre tag was escaped: {out}");
    assert!(!out.contains("&lt;code&gt;"), "{out}");
}

/// Everything off the allowlist is escaped, including anything carrying attributes. That
/// keeps handlers and javascript URLs out by construction.
///
/// The test asserts that no live markup survives. An escaped `img` tag still contains
/// the word "onerror" as inert text, which is fine.
#[test]
fn markup_off_the_allowlist_is_escaped() {
    const ALLOWED: &[&str] = &[
        "pre", "code", "b", "i", "em", "strong", "br", "ul", "ol", "li",
    ];

    for hostile in [
        "<script>alert(1)</script>",
        "<img src=x onerror=alert(1)>",
        "<a href=\"javascript:alert(1)\">x</a>",
        "<CODE onmouseover=evil()>x</CODE>",
        "<div>x</div>",
        "<code x=1>",
        "<<script>>",
    ] {
        let out = sanitize(hostile);
        for (i, _) in out.match_indices('<') {
            let rest = &out[i + 1..];
            let end = rest.find('>').unwrap_or(rest.len());
            let name = rest[..end].trim_matches('/').trim().to_ascii_lowercase();
            assert!(
                ALLOWED.contains(&name.as_str()),
                "live `<{name}>` survived from {hostile:?} -> {out:?}"
            );
        }
    }
}

#[test]
fn ampersands_and_stray_brackets_are_escaped() {
    let out = sanitize("a < b && c > d");
    assert!(out.contains("&amp;&amp;"), "{out}");
    assert!(out.contains("&gt;"), "{out}");
    assert!(!out.contains("a < b"), "bare < should be escaped: {out}");
}

/// Anki tags are whitespace-delimited, so a tag with a space silently becomes two.
#[test]
fn tags_cannot_split_into_two() {
    assert_eq!(
        normalize_tag("bayesian hierarchical models"),
        "bayesian_hierarchical_models"
    );
    assert_eq!(normalize_tag("  padded  "), "padded");
    assert_eq!(normalize_tag("already_fine"), "already_fine");
    assert!(!normalize_tag("a\tb\nc").contains(char::is_whitespace));

    let c = Card {
        tags: vec!["two words".into(), "".into()],
        ..card("some_concept", Role::Definition, "f", "b")
    };
    let note = c.to_note("deck");
    for tag in &note.tags {
        assert!(!tag.contains(' '), "tag would split: {tag:?}");
        assert!(!tag.is_empty(), "empty tag emitted");
    }
    assert!(note.tags.iter().any(|t| t.contains("some_concept")));
}

/// Cloze cards go to the cloze notetype, everything else to basic. A cloze sent to a
/// basic model produces a card that never reveals anything.
#[test]
fn cloze_cards_use_the_cloze_model() {
    assert_eq!(card("c", Role::Cloze, "f", "b").model_name(), MODEL_CLOZE);
    for role in [Role::Definition, Role::Application, Role::Contrast] {
        assert_eq!(card("c", role, "f", "b").model_name(), MODEL_BASIC);
    }
}

#[test]
fn a_note_carries_every_field_the_models_declare() {
    let c = Card {
        example: Some("<code>df.groupby('k').sum()</code>".into()),
        ..card("pandas_groupby", Role::Definition, "front", "back")
    };
    let note = c.to_note("Benkyou::Ramp");

    assert_eq!(note.deck_name, "Benkyou::Ramp");
    for field in ["Front", "Back", "Example", "Concept", "BenkyouGuid"] {
        assert!(note.fields.contains_key(field), "missing field {field}");
    }
    assert!(
        note.fields["Example"].contains("<code>"),
        "example lost its markup"
    );
}

/// A malformed address is refused before anything is built, and the refusal names the
/// form it wanted. Two guesses are worth pinning: a URL, because this posts to a bare
/// address, and an unbracketed IPv6 literal, whose colons hide the port separator.
#[test]
fn an_address_that_is_not_host_port_is_refused() {
    for bad in [
        "http://127.0.0.1:8765",
        "127.0.0.1",
        ":8765",
        "127.0.0.1:0",
        "127.0.0.1:notaport",
        "127.0.0.1:99999",
        "::1:8765",
    ] {
        let err = AnkiConnect::new(bad).expect_err(&format!("{bad} should be refused"));
        assert!(
            err.contains(bad),
            "refusal did not quote the address: {err}"
        );
    }

    for good in [
        DEFAULT_ADDR,
        "localhost:8765",
        "mac.local:43117",
        "[::1]:8765",
    ] {
        let client = AnkiConnect::new(good).unwrap_or_else(|e| panic!("{good}: {e}"));
        assert_eq!(client.addr, good);
    }
}

/// One AnkiConnect exchange: read a request, answer `result`, close. The client opens a
/// connection per call, so this serves a fixed number of them and then stops.
fn serve_fake_anki(listener: TcpListener, calls: usize) -> Vec<String> {
    respond(listener, calls, |action, _| match action {
        "version" => json!(6),
        "modelNames" => json!([MODEL_BASIC, MODEL_CLOZE]),
        "findNotes" => json!([]),
        "addNote" => json!(1234),
        _ => Value::Null,
    })
}

fn respond(
    listener: TcpListener,
    calls: usize,
    reply: impl Fn(&str, &Value) -> Value,
) -> Vec<String> {
    let mut actions = Vec::new();
    for _ in 0..calls {
        let (mut sock, _) = listener.accept().expect("accept");
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        // Read until the body is in hand. `read_to_end` blocks, because the client keeps
        // the socket open for the reply.
        loop {
            let n = sock.read(&mut buf).expect("read request");
            raw.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&raw).to_string();
            let done = match (text.find("\r\n\r\n"), body_len(&text)) {
                (Some(head), Some(len)) => raw.len() >= head + 4 + len,
                _ => n == 0,
            };
            if done || n == 0 {
                break;
            }
        }
        let text = String::from_utf8_lossy(&raw).to_string();
        let body: serde_json::Value = serde_json::from_str(
            text.split("\r\n\r\n")
                .nth(1)
                .expect("request had a body")
                .trim(),
        )
        .expect("request body was json");
        let action = body["action"].as_str().expect("action").to_string();

        let result = reply(&action, &body["params"]);
        actions.push(action);

        let payload = serde_json::json!({ "result": result, "error": null }).to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        sock.write_all(response.as_bytes()).expect("write response");
    }
    actions
}

fn body_len(request: &str) -> Option<usize> {
    request
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().to_string())
        })
        .and_then(|v| v.parse().ok())
}

/// `--anki-addr` names Anki on another machine, reached through a forwarded port. A push
/// that ignored it writes to this machine's collection, or fails with nothing listening
/// while Anki is plainly running.
#[test]
fn push_goes_to_the_address_it_was_given() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind fake anki");
    let addr = listener.local_addr().unwrap().to_string();
    assert_ne!(
        addr, DEFAULT_ADDR,
        "the fake must not be where the default points"
    );

    let dir = std::env::temp_dir().join(format!("benkyou-anki-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let cards = dir.join("cards.json");
    std::fs::write(
        &cards,
        serde_json::json!([{
            "concept_id": "pandas_groupby",
            "role": "definition",
            "front": "What does groupby do?",
            "back": "Splits, applies, combines.",
        }])
        .to_string(),
    )
    .expect("write cards");

    // version, modelNames, createDeck, findNotes, addNote. Five calls, five sockets.
    let server = std::thread::spawn(move || serve_fake_anki(listener, 5));

    let out = Command::new(env!("CARGO_BIN_EXE_benkyou"))
        .args([
            "cards",
            cards.to_str().unwrap(),
            "--deck",
            "benkyou::ramp",
            "--push",
            "--anki-addr",
            &addr,
        ])
        .output()
        .expect("run benkyou");
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.success(), "push failed: {stderr}{stdout}");

    let actions = server.join().expect("fake anki");
    assert!(
        actions.contains(&"addNote".to_string()),
        "the note never reached the address given: {actions:?}"
    );

    let body: serde_json::Value = serde_json::from_str(&stdout).expect("json report");
    assert_eq!(
        body["anki_addr"],
        serde_json::json!(addr),
        "report named the wrong host"
    );
    assert_eq!(body["added"].as_array().map(Vec::len), Some(1));

    std::fs::remove_dir_all(&dir).ok();
}

/// The dry run is the rehearsal for the push. An address the push refuses has to fail
/// here too.
#[test]
fn a_dry_run_refuses_an_address_the_push_would_refuse() {
    let dir = std::env::temp_dir().join(format!("benkyou-anki-dry-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let cards = dir.join("cards.json");
    std::fs::write(&cards, "[]").expect("write cards");

    let out = Command::new(env!("CARGO_BIN_EXE_benkyou"))
        .args([
            "cards",
            cards.to_str().unwrap(),
            "--anki-addr",
            "http://127.0.0.1:8765",
        ])
        .output()
        .expect("run benkyou");
    assert!(!out.status.success(), "a URL was accepted as an address");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("HOST:PORT"),
        "refusal did not say what was wanted: {stderr}"
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn deck_identity_and_duplicate_roles_are_checked_before_writing() {
    let a = card("frequency", Role::Definition, "Hz?", "Hertz");
    let b = card("frequency", Role::Definition, "Common?", "Common");
    assert_ne!(
        a.to_note("Physics").fields["BenkyouGuid"],
        b.to_note("Language").fields["BenkyouGuid"]
    );
    assert!(validate_cards(&[a, b], "One")
        .unwrap_err()
        .contains("duplicate"));
}

#[test]
fn only_a_unique_note_wholly_in_the_named_deck_is_migrated() {
    for (cases, requests) in [
        ("valid", 5),
        ("ambiguous", 2),
        ("wrong deck", 4),
        ("wrong id", 3),
    ] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let client = AnkiConnect::new(&listener.local_addr().unwrap().to_string()).unwrap();
        let original = card("tempo", Role::Application, "A new front", "A new back");
        let deck = "Benkyou::Music";
        let scoped = scoped_guid(deck, "tempo", Role::Application);
        let old = note_guid("tempo", Role::Application);
        let server = std::thread::spawn(move || {
            respond(listener, requests, |action, params| match action {
                "createDeck" => json!(7),
                "findNotes" => {
                    let q = params["query"].as_str().unwrap();
                    assert!(q.contains(&old) && q.contains(&scoped) && q.contains(deck));
                    if cases == "ambiguous" {
                        json!([16, 17])
                    } else {
                        json!([16])
                    }
                }
                "notesInfo" => json!([{"noteId":16,"modelName":MODEL_BASIC,
                "fields":{"BenkyouGuid":{"value":if cases=="wrong id" {"other"} else {&old}}},
                "cards":[40,41]}]),
                "cardsInfo" => json!([{"cardId":40,"note":16,"deckName":deck},
                {"cardId":41,"note":16,"deckName": if cases=="wrong deck" {"Another"} else {deck}}]),
                "updateNoteFields" => {
                    assert_eq!(params["note"]["id"], 16);
                    assert_eq!(params["note"]["fields"]["BenkyouGuid"], scoped);
                    assert_eq!(params["note"]["fields"]["Front"], "A new front");
                    Value::Null
                }
                _ => panic!("unexpected request {action}"),
            })
        });
        let report = client.push(&[original], deck).unwrap();
        assert!(report.added.is_empty());
        assert_eq!(
            report.updated.len(),
            usize::from(cases == "valid"),
            "{cases}: {report:?}"
        );
        assert_eq!(report.failed.len(), usize::from(cases != "valid"));
        assert_eq!(
            server
                .join()
                .unwrap()
                .iter()
                .any(|a| a == "updateNoteFields"),
            cases == "valid"
        );
    }
}

fn study_command(goal: &std::path::Path, args: &[&str]) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_benkyou"))
        .arg("anki")
        .arg(goal)
        .args(args)
        .env_remove("BENKYOU_ANKI_ADDR")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn study_notes_are_plain_text_private_and_stable_across_corrections() {
    use benkyou::{store, study};
    let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
    let file = tmp.path().join("test.json");
    assert!(study::anki(&file, study::CardSync::Local, None, "127.0.0.1:1").is_err());
    let mut course =
        study::Course::from_pairs("Words", "Tea <b>& 茶 :: tea\nTea <b>& 茶 :: chai").unwrap();
    store::save_json(&file, &course).unwrap();
    let preview = study_command(&file, &["--deck", "Class 1", "--anki-addr", "127.0.0.1:1"]);
    assert_eq!(preview["dry_run"], true);
    assert_eq!(
        preview["notes"]["q1"]["fields"]["Front"],
        "Tea &lt;b&gt;&amp; 茶"
    );
    let guid = &preview["notes"]["q1"]["fields"]["BenkyouGuid"];
    assert_ne!(*guid, preview["notes"]["q2"]["fields"]["BenkyouGuid"]);
    assert!(!study::log_path(&file).exists());
    course.items[0].prompt = "New question".into();
    course.items[0].hint = Some("private hint".into());
    store::save_json(&file, &course).unwrap();
    let after = study_command(&file, &["--deck", "Class 1"]);
    assert_eq!(*guid, after["notes"]["q1"]["fields"]["BenkyouGuid"]);
    assert!(!after.to_string().contains("private hint"));
    assert_ne!(
        *guid,
        study_command(&file, &["--deck", "Class 2"])["notes"]["q1"]["fields"]["BenkyouGuid"]
    );
    course.graph.goal.id = "different".into();
    store::save_json(&file, &course).unwrap();
    assert_ne!(
        *guid,
        study_command(&file, &["--deck", "Class 1"])["notes"]["q1"]["fields"]["BenkyouGuid"]
    );
}

#[test]
fn study_push_is_explicit_and_an_idempotent_update_respects_the_deck() {
    use benkyou::{store, study};
    let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
    let file = tmp.path().join("study.json");
    let course = study::Course::from_pairs("Glossary", "Tree :: 木").unwrap();
    store::save_json(&file, &course).unwrap();
    let preview = study_command(&file, &[]);
    let note = &preview["notes"]["q1"];
    let deck = preview["deck"].as_str().unwrap();
    for update in [false, true] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let expected = note.clone();
        let handle = std::thread::spawn(move || {
            respond(
                listener,
                if update { 7 } else { 5 },
                |action, data| match action {
                    "version" => json!(6),
                    "modelNames" => json!([MODEL_BASIC, MODEL_CLOZE]),
                    "createDeck" => json!(1),
                    "findNotes" => {
                        assert!(data["query"]
                            .as_str()
                            .unwrap()
                            .contains(expected["fields"]["BenkyouGuid"].as_str().unwrap()));
                        if update {
                            json!([10])
                        } else {
                            json!([])
                        }
                    }
                    "notesInfo" => json!([{"noteId":10,"modelName":MODEL_BASIC,"cards":[11],
                "fields":{"BenkyouGuid":{"value":expected["fields"]["BenkyouGuid"]}}}]),
                    "cardsInfo" => json!([{"note":10,"deckName":expected["deckName"],"cardId":11}]),
                    "updateNoteFields" => {
                        assert!(update);
                        assert_eq!(data["note"]["id"], 10);
                        assert_eq!(data["note"]["fields"], expected["fields"]);
                        Value::Null
                    }
                    "addNote" => {
                        assert!(!update);
                        assert_eq!(data["note"]["options"]["allowDuplicate"], true);
                        assert_eq!(data["note"]["fields"], expected["fields"]);
                        json!(10)
                    }
                    other => panic!("unexpected {other}"),
                },
            )
        });
        let result = study_command(&file, &["--push", "--anki-addr", &addr]);
        handle.join().unwrap();
        assert_eq!(result["deck"], deck);
        assert_eq!(
            result[if update { "updated" } else { "added" }],
            json!([note["fields"]["BenkyouGuid"]])
        );
    }
}

#[test]
fn anki_snapshot_controls_only_matching_reviews_after_local_success() {
    use benkyou::{store, study};
    use study::{Action, Request, Runner};
    let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
    let file = tmp.path().join("study.json");
    let mut course = study::Course::from_pairs(
        "Study",
        "one :: 1\ntwo :: 2\nthree :: 3\nfour :: 4\nfive :: 5\nsix :: 6",
    )
    .unwrap();
    store::save_json(&file, &course).unwrap();
    let act = |action| study::act(&file, Request::new(action), &Runner::default()).unwrap();
    act(Action::Open);
    let mut note = Request::new(Action::Save);
    note.edits.note = Some("private study notes".into());
    let saved = study::act(&file, note, &Runner::default()).unwrap();
    let prep = study_command(&file, &["--deck", "Benkyou::Test"]);
    assert!(!prep.to_string().contains("private study notes"));
    let fake = |flag, wrong_deck: bool| {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let notes = prep["notes"].clone();
        let handle = std::thread::spawn(move || {
            respond(listener, 6, |action, data| match action {
                "version" => json!(6),
                "findCards" => {
                    let q = data["query"].as_str().unwrap();
                    assert!(q.contains(r#""deck:Benkyou::Test" -"deck:Benkyou::Test::*""#));
                    assert!(q.contains("BenkyouGuid:benkyou:study:"));
                    if q.ends_with(" is:due") {
                        json!([1, 3])
                    } else if q.ends_with(" is:new") {
                        json!([2])
                    } else if q.contains("is:suspended") {
                        json!([4])
                    } else {
                        json!([1, 2, 3, 4, 5])
                    }
                }
                "cardsInfo" => {
                    let deck = if wrong_deck {
                        "elsewhere"
                    } else {
                        "Benkyou::Test"
                    };
                    let mut rows = Vec::new();
                    for id in 1..=5 {
                        let mut fields = json!({});
                        for (k, v) in notes[format!("q{id}")]["fields"].as_object().unwrap() {
                            fields[k] = json!({"value":v});
                        }
                        if id == 3 {
                            fields["Front"]["value"] = json!("edited on phone");
                        }
                        rows.push(json!({
                            "cardId":id, "note":id+10, "fields":fields, "modelName":MODEL_BASIC,
                            "deckName":deck, "reps":8, "lapses":2
                        }));
                    }
                    Value::Array(rows)
                }
                _ => panic!("unexpected write {action}"),
            })
        });
        let result = study::anki(&file, flag, Some("Benkyou::Test".into()), &addr);
        handle.join().unwrap();
        result
    };
    let status = fake(study::CardSync::Pull, false).unwrap();
    assert_eq!(status["summary"]["use_anki"], false);
    for key in ["due", "new", "inactive", "changed", "missing", "scheduled"] {
        assert_eq!(status["summary"]["counts"][key], 1);
    }
    assert_eq!(status["items"]["q1"]["reviews"], 8);
    assert!(!store::fluency_path(&file).exists());
    let delegated = fake(study::CardSync::UseAnki, false).unwrap();
    assert_eq!(delegated["summary"]["use_anki"], true);
    let s = act(Action::Open);
    assert_eq!(s["revision"], saved["revision"]);
    assert_eq!(s["inventory"]["new"], 6);
    assert_eq!(s["note"], "private study notes");
    for i in 1..=6 {
        let result = act(Action::Answer {
            answer: i.to_string(),
        });
        assert_eq!(
            result["credit"]["due_day"].is_null(),
            matches!(i, 1 | 2 | 5)
        );
        act(Action::Continue);
    }
    let report = study::agenda(&file).unwrap();
    assert_eq!(report["anki"]["delegated"], 3);
    assert!(!report["brief"].to_string().contains("Benkyou::Test"));
    // The tutor rotation follows the same ownership as the live queue,
    // even after every saved local date passes.
    let fpath = store::fluency_path(&file);
    let original = store::load_fluencies(&fpath).unwrap();
    let mut overdue = original.clone();
    for topic in overdue.values_mut() {
        topic.history[0].scheduled = Some(1);
    }
    store::save_fluencies(&fpath, &overdue).unwrap();
    assert_eq!(
        study::ConceptPlan::load(&file).unwrap().rotation,
        ["q3", "q4", "q6"]
    );
    assert_eq!(study::overview(&file).unwrap()["inventory"]["due"], 3);
    store::save_fluencies(&fpath, &original).unwrap();
    let before = std::fs::read(study::log_path(&file)).unwrap();
    assert!(fake(study::CardSync::Pull, true).is_err());
    assert_eq!(std::fs::read(study::log_path(&file)).unwrap(), before);
    course.items[0].prompt = "Edited locally".into();
    store::save_json(&file, &course).unwrap();
    assert_eq!(study::overview(&file).unwrap()["inventory"]["anki"], 2);
    study_command(&file, &["--local", "--anki-addr", "127.0.0.1:1"]);
    assert_eq!(study::overview(&file).unwrap()["inventory"]["waiting"], 6);
    assert_eq!(study::overview(&file).unwrap()["inventory"]["anki"], 0);
}
