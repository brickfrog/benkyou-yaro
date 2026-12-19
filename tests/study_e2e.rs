//! Full CLI round trips. No shared goal directory, browser, account or model.
use benkyou::store::Scratch;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

mod support;

struct Learner(Scratch);

impl Learner {
    fn new() -> Self {
        Self(Scratch::new(&std::env::temp_dir()).unwrap())
    }
    fn root(&self) -> &Path {
        self.0.path()
    }
    fn goal(&self, name: &str) -> PathBuf {
        self.root().join(format!("data/benkyou/goals/{name}.json"))
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_benkyou"))
            .args(args)
            .env("XDG_DATA_HOME", self.root().join("data"))
            .env("XDG_STATE_HOME", self.root().join("state"))
            .env("XDG_CACHE_HOME", self.root().join("cache"))
            .env("TMPDIR", self.root())
            .output()
            .unwrap()
    }
    fn ok(&self, args: &[&str]) -> Value {
        let o = self.run(args);
        assert!(
            o.status.success(),
            "{args:?} failed: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn error(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert!(!o.status.success(), "{args:?} should have been refused");
        String::from_utf8(o.stderr).unwrap()
    }
    fn pairs(&self, text: &str) {
        let file = self.root().join("input.txt");
        fs::write(&file, text).unwrap();
        self.ok(&["init", "test", "--pairs", file.to_str().unwrap()]);
    }
}

fn complete(name: &str, expected: usize) {
    let l = Learner::new();
    let material = l.ok(&["schema", "--study", "--sample", name]);
    let input = l.ok(&["init", name, "--sample", name]);
    assert_eq!(input["study"]["inventory"]["activities"], expected);
    let mut state = l.ok(&["next", name]);
    let mut visited = std::collections::BTreeSet::new();
    for _ in 0..60 {
        let p = &state["prompt"];
        let rev = state["revision"].as_str().unwrap();
        assert_eq!(
            state,
            l.ok(&["next", name]),
            "a fresh process must resume the same step"
        );
        if state["phase"] == "summary" {
            break;
        }
        let item = material["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == p["id"])
            .unwrap();
        let mut args = vec!["next", name, "--revision", rev];
        let text;
        match state["phase"].as_str().unwrap() {
            "question" => {
                if name == "algorithms" && p["id"] == "pair" {
                    assert!(visited.contains(&json!("complement").to_string()));
                    assert!(visited.contains(&json!("order").to_string()));
                }
                assert!(visited.insert(p["id"].to_string()), "repeat: {p}");
                for field in [
                    "answer_key",
                    "explanation",
                    "answers",
                    "value",
                    "answer",
                    "rubric",
                    "sample",
                    "hint",
                ] {
                    assert!(p.get(field).is_none(), "leaked {field}: {p}");
                }
                let kind = p["kind"].as_str().unwrap();
                match kind {
                    "lesson" => args.push("--continue"),
                    "code" => {
                        let code = &p["code"];
                        let work = Path::new(
                            code["workspace"]
                                .as_str()
                                .unwrap_or_else(|| panic!("code missing: {p}")),
                        );
                        assert!(work.starts_with(l.root()));
                        assert!(!work.join("check").exists());
                        let run = l.ok(&["next", name, "--run", "--revision", rev]);
                        assert_eq!(run["output"]["exit"], 0);
                        assert!(run["credit"].is_null());
                        let id = item["id"].as_str().unwrap();
                        let mut file = "solution.py";
                        let body = match id {
                            "sql" => {
                                file = "answer.sql";
                                "SELECT name, (SELECT COUNT(*) FROM loans WHERE branch = b.name AND returned = 0) FROM branches AS b ORDER BY name"
                            }
                            "debug" => {
                                file = "renew.py";
                                "def renew(due_day, today, holds):\n    return due_day + 14 if today <= due_day and holds == 0 else None\n"
                            }
                            "terminal" => {
                                file = "report.sh";
                                "grep '^late\t' | cut -f2 | LC_ALL=C sort -u\n"
                            }
                            "artifact" => {
                                file = "policy.json";
                                r#"{"email_enabled":true,"reminder_days":[7,1],"loan_days":21,"renewal_limit":2}"#
                            }
                            "pair" => {
                                r#"def pair_sum(values, target):
    earlier = {}
    for j, v in enumerate(values):
        if target-v in earlier:
            return (earlier[target-v], j)
        if v not in earlier:
            earlier[v] = j
"#
                            }
                            "gap" => {
                                r#"def longest_gap(readings):
    left, answer = {}, 0
    for index, x in enumerate(readings):
        if x not in left:
            left[x] = index
        answer = max(answer, index-left[x])
    return answer
"#
                            }
                            _ => unreachable!(),
                        };
                        fs::write(work.join(file), body).unwrap();
                        state = l.ok(&[
                            "next",
                            name,
                            "--submit",
                            "--revision",
                            run["revision"].as_str().unwrap(),
                        ]);
                        assert_eq!(state["output"]["verdict"], "Pass", "{state}");
                        continue;
                    }
                    _ => {
                        text = match kind {
                            "recall" => item["answers"][0].as_str().unwrap().into(),
                            "choice" => item["answer"].as_str().unwrap().into(),
                            "number" => {
                                format!("{} {}", item["value"], item["unit"].as_str().unwrap_or(""))
                            }
                            "sequence" => item["parts"].to_string(),
                            "self" => "An independent response.".to_string(),
                            _ => unreachable!(),
                        };
                        args.extend(["--answer", &text]);
                    }
                }
            }
            "rating" => {
                assert!(p["rubric"].is_array());
                assert!(state["credit"].is_null());
                args.extend(["--rate", "good"]);
            }
            "feedback" => {
                assert_eq!(state["credit"]["score"], 1.0, "{p}");
                // Some starter topics require more than one checkpoint.
                let needs_more = matches!(
                    p["id"].as_str().unwrap(),
                    "trace-map" | "complement" | "tea-en" | "assemble" | "meaning" | "reverse-co2"
                );
                assert_eq!(state["credit"]["demonstrated"], !needs_more, "{p}");
                if p["kind"] == "self" {
                    assert_eq!(state["credit"]["source"], "self_rated");
                }
                args.push("--continue");
            }
            other => panic!("{other}"),
        }
        state = l.ok(&args);
    }
    assert_eq!(state["phase"], "summary");
    assert_eq!(state["summary"]["activities"], expected, "{state}");
    let samples = l.ok(&["samples"]);
    let catalog = samples
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == name)
        .unwrap();
    assert_eq!(catalog["title"], state["target"]);
    assert_eq!(catalog["activities"], state["summary"]["activities"]);
    assert_eq!(catalog["seconds"], state["summary"]["estimated"]);
    assert_eq!(state["inventory"]["demonstrated"], 4);
    assert_eq!(state["inventory"]["due"], 0);
    assert_eq!(state["inventory"]["new"], 0);
    assert_eq!(l.ok(&["overview", name])["sessions"], 1);
    let done = l.ok(&["next", name, "--new"]);
    assert_eq!(done["phase"], "summary");
    assert_eq!(done["summary"]["activities"], 0);
    let extra = l.ok(&["next", name, "--new", "--mode", "extra"]);
    assert_eq!(extra["phase"], "question");
    assert_eq!(l.ok(&["goals"])["goals"].as_array().unwrap().len(), 1);
}

#[test]
fn a_mandarin_exchange_from_first_word_to_conversation() {
    complete("mandarin", 11);
}
#[test]
fn a_chemistry_session_with_calculations_and_a_self_check() {
    complete("chemistry", 11);
}
#[test]
fn a_python_session_gates_runs_and_grades_two_distinct_problems() {
    if support::sandbox().is_some() {
        complete("algorithms", 7);
    }
}

#[test]
fn library_workshop_runs_every_non_kata_kind_and_preserves_exercise_identity() {
    if support::sandbox().is_some() {
        complete("workshop", 8);
    }
    let learner = Learner::new();
    learner.ok(&["init", "lab", "--sample", "workshop"]);
    let bundle = learner.ok(&["export", "lab", "--bundle"]);
    for (entry, kind) in bundle["exercises"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["sql", "debug", "terminal", "artifact"])
    {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/study/workshop")
            .join(kind);
        assert_eq!(
            entry["digest"],
            benkyou::digest::exercise_digest(&source).unwrap()
        );
    }
}

#[test]
fn interview_schedule_plan_and_authoring_agree_on_the_next_skill() {
    let l = Learner::new();
    let graph = l.ok(&["schema"]);
    let file = l.root().join("graph.json");
    fs::write(&file, graph.to_string()).unwrap();
    l.ok(&["init", "ramp", "--from", file.to_str().unwrap()]);
    for id in ["pod_lifecycle", "kubectl_inspect"] {
        l.ok(&["record", "ramp", id, "pass"]);
    }
    l.ok(&["practice", "ramp", "kubectl_inspect", "1"]);
    let target = "debug_crashloop";
    assert_eq!(l.ok(&["fringe", "ramp"])["ready_for"], json!([target]));
    assert_eq!(l.ok(&["session", "ramp"])["focus"], target);
    assert_eq!(l.ok(&["plan", "ramp", target])["plan"][0], target);
    assert_eq!(
        l.ok(&["order", "ramp", "--kind", "exercise"])["node"]["id"],
        target
    );
    assert_eq!(l.ok(&["next", "ramp"])["prompt"]["node"], target);
}

#[test]
fn repeated_grades_and_resubmitting_the_same_program_in_study_agree() {
    if support::sandbox().is_none() {
        return;
    }
    let l = Learner::new();
    l.ok(&["init", "python", "--sample", "algorithms"]);
    l.ok(&["practice", "python", "trace", "1"]);
    let first = l.ok(&["next", "python", "--topic", "find_pair"]);
    let work = Path::new(first["prompt"]["code"]["workspace"].as_str().unwrap());
    assert!(work.starts_with(l.root()));
    let bank = l.ok(&["items", "--concept", "find_pair"]);
    assert_eq!(bank["items"][0]["last_gate"]["passed"], true);
    let digest = bank["items"][0]["digest"].as_str().unwrap();
    let args = [
        "grade",
        digest,
        "--work",
        work.parent().unwrap().to_str().unwrap(),
        "--goal",
        "python",
    ];
    // The starter passes the no-solution inputs and fails every real pair.
    for counted in [true, false] {
        let out = l.run(&args);
        assert!(!out.status.success());
        let body: Value = serde_json::from_slice(&out.stdout).unwrap();
        let score = body["verdict"]["Fail"]["correctness"].as_f64().unwrap();
        assert!(score > 0.0 && score < 1.0);
        assert_eq!(body["practice"]["counted"], counted);
        assert_eq!(body["practice"]["demonstrated"], false);
    }
    assert_eq!(
        l.ok(&["fringe", "python"])["ready_for"],
        json!(["find_pair"])
    );
    fs::write(work.join("solution.py"), PAIR_SOLUTION).unwrap();
    let success = l.ok(&args);
    assert_eq!(success["practice"]["counted"], true);
    assert_eq!(success["practice"]["demonstrated"], true);
    let repeated = l.ok(&args);
    assert_eq!(repeated["practice"]["counted"], false);
    let submitted = l.ok(&["next", "python", "--submit"]);
    assert_eq!(submitted["output"]["verdict"], "Pass");
    assert_eq!(submitted["credit"]["counted"], false);
    assert_eq!(
        submitted["credit"]["mastery"],
        success["practice"]["mastery"]
    );
    assert_eq!(
        submitted["credit"]["due_day"],
        success["practice"]["due_day"]
    );
    let map = l.ok(&["topics", "python"]);
    assert_eq!(map["topics"][1]["attempts"], 2);
    assert_eq!(map["topics"][2]["requires"], json!([]));
}

#[test]
fn draft_hint_note_retry_and_saved_session_survive_processes() {
    let l = Learner::new();
    l.ok(&["init", "cafe", "--sample", "mandarin"]);
    l.ok(&["next", "cafe"]);
    let first = l.ok(&["next", "cafe", "--continue"]);
    let rev = first["revision"].as_str().unwrap();
    l.ok(&[
        "next",
        "cafe",
        "--draft",
        "t",
        "--note",
        "Tone 2",
        "--star",
        "--revision",
        rev,
    ]);
    assert!(l
        .error(&["next", "cafe", "--answer", "tea", "--revision", rev])
        .contains("changed"));
    let resumed = l.ok(&["next", "cafe"]);
    assert_eq!(resumed["draft"], "t");
    assert_eq!(resumed["starred"], true);
    assert_eq!(l.ok(&["notes", "cafe"])[0]["note"], "Tone 2");
    let hint = l.ok(&["next", "cafe", "--hint"]);
    assert!(hint["prompt"]["hint"].is_string());
    let assisted = l.ok(&["next", "cafe", "--answer", "tea"]);
    assert_eq!(assisted["credit"]["demonstrated"], false);
    assert_eq!(assisted["credit"]["assisted"], true);
    l.error(&["next", "cafe", "--answer", "tea"]);
    let other = l.ok(&["next", "cafe", "--continue"]);
    assert_eq!(other["prompt"]["id"], "coffee-choice");
    let again = l.ok(&["next", "cafe", "--skip"]);
    assert_eq!(again["prompt"]["id"], "tea-en");
    assert!(again["prompt"]["hint"].is_null());
    let clean = l.ok(&["next", "cafe", "--answer", "  TEA  "]);
    assert_eq!(clean["credit"]["demonstrated"], false);
    assert_eq!(clean["credit"]["assisted"], false);
    assert_eq!(clean["credit"]["score"], 1.0);
    assert_eq!(clean["summary"]["skipped"], 1);
    let summary = l.ok(&["next", "cafe", "--finish"]);
    assert_eq!(summary["summary"]["assisted"], 1);
    assert_eq!(summary["notes"][0]["note"], "Tone 2");
    let review = l.ok(&["next", "cafe", "--new", "--mode", "review"]);
    assert_eq!(review["prompt"]["id"], "tea-en");
}

#[test]
fn any_subject_from_pairs_and_no_repeat_padding() {
    let l = Learner::new();
    l.pairs("Author of Beloved :: Toni Morrison\nComposer of The Four Seasons\tAntonio Vivaldi\n");
    l.error(&["init", "test", "--sample", "chemistry"]);
    let first = l.ok(&["next", "test"]);
    assert_eq!(first["prompt"]["kind"], "recall");
    l.error(&["next", "test", "--new"]);
    assert_eq!(
        l.ok(&["next", "test", "--answer", "no idea"])["credit"]["score"],
        0.0
    );
    l.ok(&["next", "test", "--continue"]);
    l.ok(&["next", "test", "--answer", "Antonio Vivaldi"]);
    l.ok(&["next", "test", "--continue"]);
    l.ok(&["next", "test", "--answer", "Toni   Morrison"]);
    let summary = l.ok(&["next", "test", "--continue"]);
    assert_eq!(summary["summary"]["activities"], 3);
    assert_eq!(summary["revisit"], json!([]));
    assert_eq!(summary["inventory"]["waiting"], 2);
    assert_eq!(
        summary["inventory"]["next_due"].as_i64().unwrap(),
        summary["today"].as_i64().unwrap() + 1
    );
}

#[test]
fn editing_an_active_prompt_never_grades_against_an_invisible_answer() {
    let l = Learner::new();
    l.pairs("The capital of Canada :: Ottawa");
    l.ok(&["next", "test"]);
    l.ok(&["next", "test", "--draft", "Ott"]);
    let path = l.goal("test");
    let mut course: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    course["items"][0]["answers"] = json!(["something else"]);
    fs::write(&path, course.to_string()).unwrap();
    l.error(&["next", "test", "--answer", "Ottawa"]);
    let changed = l.ok(&["next", "test"]);
    assert_eq!(changed["phase"], "changed");
    assert_eq!(changed["draft"], "Ott");
    assert_eq!(l.ok(&["next", "test", "--finish"])["phase"], "summary");
    assert_eq!(l.ok(&["next", "test", "--new"])["phase"], "question");
}

#[test]
fn graph_repairs_do_not_erase_authored_material() {
    let l = Learner::new();
    l.ok(&["init", "m", "--sample", "mandarin"]);
    l.ok(&["validate", "m"]);
    l.ok(&["seed", "m", "--prior", "drinks=0.6"]);
    l.ok(&["record", "m", "drinks", "pass"]);
    assert_eq!(l.ok(&["overview", "m"])["inventory"]["activities"], 11);
}

#[test]
fn rejects_bad_settings_bad_material_and_unsafe_names() {
    let l = Learner::new();
    l.error(&["init", "../data", "--sample", "mandarin"]);
    l.error(&["init", "bad.session", "--sample", "mandarin"]);
    l.error(&["next", "test", "--minutes", "0"]);
    l.error(&["next", "test", "--size", "101"]);
    l.error(&["next", "test", "--hint", "--skip"]);
    l.error(&["study", "--unsafe-host"]);
    let mut course = l.ok(&["schema", "--study"]);
    course["items"][1]["node"] = json!("missing");
    let bad = l.root().join("bad.json");
    fs::write(&bad, course.to_string()).unwrap();
    assert!(l
        .error(&["init", "bad", "--from", bad.to_str().unwrap()])
        .contains("unknown topic"));
    assert!(!l.goal("bad").exists());
}

#[test]
fn concurrent_editors_can_only_commit_the_same_revision_once() {
    let l = Learner::new();
    l.pairs("Command for usage :: --help");
    let session = l.ok(&["next", "test"]);
    let rev = session["revision"].as_str().unwrap();
    let submit = || l.run(&["next", "test", "--answer", "--help", "--revision", rev]);
    let results = std::thread::scope(|s| {
        let a = s.spawn(submit);
        let b = s.spawn(submit);
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(results.iter().filter(|o| o.status.success()).count(), 1);
    let rejected = results.iter().find(|o| !o.status.success()).unwrap();
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("changed in another"));
    let feedback = l.ok(&["next", "test", "--note", "--version"]);
    assert_eq!(feedback["note"], "--version");
    assert_eq!(feedback["summary"]["correct"], 1);
    let f = benkyou::store::load_fluencies(&benkyou::store::fluency_path(&l.goal("test"))).unwrap();
    assert_eq!(f["q1"].attempts, 1);
    assert_eq!(f["q1"].history.len(), 1);
    assert_eq!(l.ok(&["ask", "test"])["stop"], "complete");
    assert_eq!(l.ok(&["ask", "test", "--node", "q1"])["ask"], "q1");
}

#[test]
fn a_brief_can_be_filled_previewed_and_added_alongside_an_active_draft() {
    let l = Learner::new();
    l.pairs("What is the capital of Peru? :: Lima");
    l.ok(&["next", "test"]);
    l.ok(&[
        "next",
        "test",
        "--answer",
        "private answer",
        "--note",
        "private note",
        "--star",
    ]);
    let end = l.ok(&["next", "test", "--finish"]);
    let brief = &end["follow_up"];
    assert_eq!(brief["order"], "study");
    assert_eq!(brief["context"]["existing_material"][0]["id"], "q1");
    assert!(!brief.to_string().contains("private"));
    assert!(!brief.to_string().contains("Lima"));
    assert!(!brief.to_string().contains("submission"));
    let goal = l.goal("test");
    let before = fs::read(&goal).unwrap();
    l.ok(&["next", "test", "--new"]);
    let active = l.ok(&["next", "test", "--draft", "Li"]);
    let order = l.ok(&[
        "order", "test", "--kind", "study", "--node", "q1", "--count", "1",
    ]);
    let mut item = order["write"]["template"].clone();
    item["kind"] = json!("recall");
    item["id"] = json!("reverse");
    item["prompt"] = json!("Lima is the capital of which country?");
    item["answers"] = json!(["Peru", "Perú"]);
    let file = l.root().join("addition.json");
    fs::write(&file, json!([item]).to_string()).unwrap();
    let input = file.to_str().unwrap();
    assert_eq!(
        l.ok(&["add", "test", "--from", input, "--preview"])["added_items"],
        1
    );
    assert_eq!(before, fs::read(&goal).unwrap());
    assert_eq!(l.ok(&["add", "test", "--from", input])["activities"], 2);
    assert!(l
        .error(&["add", "test", "--from", input])
        .contains("duplicate"));
    let resumed = l.ok(&["next", "test"]);
    assert_eq!(resumed["draft"], "Li");
    assert_eq!(resumed["note"], "private note");
    assert_eq!(resumed["revision"], active["revision"]);
    l.ok(&["next", "test", "--answer", "Lima"]);
    assert_eq!(
        l.ok(&["next", "test", "--continue"])["prompt"]["id"],
        "reverse"
    );
    let export = l.ok(&["export", "test"]);
    assert_eq!(export["items"].as_array().unwrap().len(), 2);
    assert_eq!(export["state"]["evidence"], json!([]));
    assert!(!export.to_string().contains("private"));
}

#[test]
fn legacy_skill_probe_is_a_diagnostic_and_calls_for_a_checked_exercise() {
    let l = Learner::new();
    let mut course = l.ok(&["schema", "--study", "--sample", "algorithms"]);
    course["items"] = json!([]);
    course["nodes"].as_array_mut().unwrap().remove(0);
    course["edges"].as_array_mut().unwrap().remove(0);
    let file = l.root().join("legacy.json");
    fs::write(&file, course.to_string()).unwrap();
    l.ok(&["init", "old", "--from", file.to_str().unwrap()]);
    let first = l.ok(&["next", "old"]);
    assert_eq!(first["prompt"]["diagnostic"], true);
    assert_eq!(first["prompt"]["id"], "@probe:find_pair");
    let guide = course["nodes"][0]["probe_answer"].as_str().unwrap();
    assert!(!first.to_string().contains(guide));
    assert!(first["prompt"].get("answer_key").is_none());
    let comparison = l.ok(&["next", "old", "--answer", "My idea"]);
    assert_eq!(comparison["prompt"]["answer_key"], guide);
    let feedback = l.ok(&["next", "old", "--rate", "good"]);
    assert_eq!(feedback["credit"]["source"], "diagnostic");
    assert_eq!(feedback["inventory"]["demonstrated"], 0);
    let summary = l.ok(&["next", "old", "--continue"]);
    assert_eq!(summary["phase"], "summary");
    assert_eq!(summary["inventory"]["due"], 0);
    assert_eq!(summary["inventory"]["blocked"], 2);
    assert_eq!(summary["inventory"]["needs_practice"], json!(["find_pair"]));
    assert_eq!(summary["follow_up"]["order"], "exercise");
    assert_eq!(
        summary["follow_up"]["attach"]["items"][0]["node"],
        "find_pair"
    );
    assert_eq!(l.ok(&["next", "old", "--new"])["phase"], "summary");
    assert_eq!(
        l.ok(&["next", "old", "--new", "--mode", "extra"])["phase"],
        "question"
    );
}

#[test]
fn malformed_imports_and_repairs_that_orphan_material_leave_the_source_intact() {
    let l = Learner::new();
    let mut data = l.ok(&["schema", "--study"]);
    data["items"] = json!([]);
    data["nodes"][0]["probe"] = json!(" ");
    let source = l.root().join("source.json");
    fs::write(&source, data.to_string()).unwrap();
    assert!(l
        .error(&["init", "broken", "--from", source.to_str().unwrap()])
        .contains("needs a prompt"));
    assert!(!l.goal("broken").exists());
    l.pairs("Name one moon of Mars :: Phobos");
    let goal = l.goal("test");
    let mut data = l.ok(&["export", "test"]);
    data["nodes"][0]["relevance"] = json!(0);
    fs::write(&goal, data.to_string()).unwrap();
    let original = fs::read(&goal).unwrap();
    for args in [
        &["validate", "test", "--preview"][..],
        &["validate", "test"],
    ] {
        let o = l.run(args);
        assert!(!o.status.success());
        let report: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert!(report["material_issue"].is_string());
        assert_eq!(fs::read(&goal).unwrap(), original);
    }
}

const PAIR_SOLUTION: &str = r#"def pair_sum(values, target):
    seen = {}
    for j, item in enumerate(values):
        if target-item in seen:
            return (seen[target-item], j)
        seen.setdefault(item, j)
"#;

#[test]
fn an_assisted_program_must_be_rebuilt_in_a_fresh_workspace() {
    if support::sandbox().is_none() {
        return;
    }
    let l = Learner::new();
    let mut course = l.ok(&["schema", "--study", "--sample", "algorithms"]);
    course["nodes"] = json!([course["nodes"][1]]);
    course["edges"] = json!([]);
    course["items"] = json!([course["items"][4]]);
    let source = l.root().join("single.json");
    fs::write(&source, course.to_string()).unwrap();
    l.ok(&["init", "pair", "--from", source.to_str().unwrap()]);
    let code = PAIR_SOLUTION;
    let first = l.ok(&["next", "pair"]);
    let work = |s: &Value| {
        PathBuf::from(s["prompt"]["code"]["workspace"].as_str().unwrap()).join("solution.py")
    };
    let first_file = work(&first);
    let starter = fs::read_to_string(&first_file).unwrap();
    l.ok(&["next", "pair", "--hint"]);
    fs::write(&first_file, code).unwrap();
    let credit = l.ok(&["next", "pair", "--submit"]);
    assert_eq!(credit["result"]["result"], "assisted");
    assert_eq!(credit["credit"]["demonstrated"], false);
    let summary = l.ok(&["next", "pair", "--continue"]);
    assert_eq!(summary["phase"], "summary");
    assert_eq!(summary["inventory"]["due"], 1);
    let retry = l.ok(&["next", "pair", "--new"]);
    let next_file = work(&retry);
    assert_ne!(first_file, next_file);
    assert_eq!(fs::read_to_string(&next_file).unwrap(), starter);
    fs::write(&next_file, code).unwrap();
    let credit = l.ok(&["next", "pair", "--submit"]);
    assert_eq!(credit["credit"]["demonstrated"], true);
    assert_eq!(credit["credit"]["counted"], true);
    assert_eq!(fs::read_to_string(&first_file).unwrap(), code);
}

#[test]
fn the_course_and_addition_in_the_guide_work_together() {
    let l = Learner::new();
    let doc = include_str!("../docs/STUDY.md");
    let mut examples = doc
        .split("```json\n")
        .skip(1)
        .map(|s| s.split("```").next().unwrap());
    let material = l.root().join("rhythm.json");
    fs::write(&material, examples.next().unwrap()).unwrap();
    l.ok(&["init", "rhythm", "--from", material.to_str().unwrap()]);
    assert_eq!(l.ok(&["next", "rhythm"])["prompt"]["id"], "bar");
    let number = l.ok(&["next", "rhythm", "--continue"]);
    assert_eq!(number["prompt"]["id"], "rest");
    assert_eq!(number["inventory"]["blocked"], 1);
    l.ok(&["next", "rhythm", "--answer", "1"]);
    assert_eq!(
        l.ok(&["next", "rhythm", "--continue"])["prompt"]["id"],
        "perform"
    );
    l.ok(&[
        "next",
        "rhythm",
        "--answer",
        "I clapped on one, three and four",
    ]);
    l.ok(&["next", "rhythm", "--rate", "good"]);
    let end = l.ok(&["next", "rhythm", "--continue"]);
    assert_eq!(end["inventory"]["demonstrated"], 2);
    let input = l.root().join("more.json");
    fs::write(&input, examples.next().unwrap()).unwrap();
    l.ok(&[
        "add",
        "rhythm",
        "--from",
        input.to_str().unwrap(),
        "--preview",
    ]);
    l.ok(&["add", "rhythm", "--from", input.to_str().unwrap()]);
    assert_eq!(
        l.ok(&["next", "rhythm", "--new"])["prompt"]["id"],
        "reverse"
    );
    assert_eq!(
        l.ok(&["next", "rhythm", "--answer", "a minim"])["credit"]["score"],
        1.0
    );
}

#[test]
fn topic_map_explains_prerequisites_and_focused_practice_stays_on_topic() {
    let l = Learner::new();
    l.ok(&["init", "language", "--sample", "mandarin"]);
    let map = l.ok(&["topics", "language"]);
    let topics = map["topics"].as_array().unwrap();
    let cups = topics.iter().find(|v| v["id"] == "cups").unwrap();
    assert_eq!(cups["requires"], json!(["drinks"]));
    assert_eq!(topics[0]["attempts"], 0);
    assert!(l
        .error(&["next", "language", "--topic", "cups"])
        .contains("drinks"));
    assert!(l
        .error(&["next", "language", "--topic", "nothing"])
        .contains("unknown topic"));
    assert!(!benkyou::study::log_path(&l.goal("language")).exists());
    let first = l.ok(&["next", "language", "--topic", "drinks"]);
    assert_eq!(first["options"]["mode"], "extra");
    assert_eq!(first["options"]["topic"], "drinks");
    assert_eq!(l.ok(&["next", "language"]), first);
    l.ok(&["next", "language", "--continue"]);
    l.ok(&["next", "language", "--answer", "tea"]);
    let choice = l.ok(&["next", "language", "--continue"]);
    assert_eq!(choice["prompt"]["id"], "coffee-choice");
    let done = l.ok(&["next", "language", "--skip"]);
    assert_eq!(done["phase"], "summary");
    assert!(done["inventory"]["new"].as_u64().unwrap() > 0);
    let map = l.ok(&["topics", "language"]);
    assert_eq!(map["recent"][0]["correct"], 1);
    assert_eq!(map["topics"][0]["attempts"], 1);
    assert_eq!(map["topics"][0]["demonstrated"], false);
    assert_eq!(map["topics"][0]["completed"], 1);
    assert_eq!(map["topics"][0]["checkpoints"], 2);
    assert!(l
        .error(&["next", "language", "--new", "--topic", "cups"])
        .contains("drinks"));
    let pending = l.ok(&["next", "language", "--new", "--topic", "drinks"]);
    assert_eq!(pending["prompt"]["id"], "coffee-choice");
    assert_eq!(
        l.ok(&["next", "language", "--answer", "咖啡"])["credit"]["demonstrated"],
        true
    );
    l.ok(&["next", "language", "--finish"]);
    let unlocked = l.ok(&["next", "language", "--new", "--topic", "cups"]);
    assert_eq!(unlocked["prompt"]["node"], "cups");
}

#[test]
fn replacing_a_generated_probe_keeps_its_notes_in_the_notebook() {
    let l = Learner::new();
    l.pairs("Spell the past tense of go :: went");
    let path = l.goal("test");
    let mut course = l.ok(&["export", "test"]);
    let items = course["items"].take();
    course.as_object_mut().unwrap().remove("items");
    fs::write(&path, course.to_string()).unwrap();
    let input = l.root().join("items.json");
    fs::write(&input, items.to_string()).unwrap();
    let args = ["add", "test", "--from", input.to_str().unwrap()];
    assert_eq!(l.ok(&["next", "test"])["prompt"]["id"], "@probe:q1");
    l.ok(&[
        "next",
        "test",
        "--star",
        "--note",
        "This verb is irregular.",
    ]);
    assert!(l.error(&args).contains("finish the active prompt"));
    l.ok(&["next", "test", "--finish"]);
    l.ok(&args);
    let notes = l.ok(&["notes", "test"]);
    assert_eq!(notes[0]["note"], "This verb is irregular.");
    assert_eq!(notes[0]["prompt"], "Spell the past tense of go");
    assert_eq!(notes[0]["archived"], true);
    assert_eq!(l.ok(&["overview", "test"])["has_notebook"], true);
    assert_eq!(l.ok(&["next", "test", "--new"])["prompt"]["id"], "q1");
}

#[test]
fn a_rewritten_probe_and_a_reopened_pass_can_both_be_asked_again() {
    let l = Learner::new();
    l.pairs("One plus one :: 2\nTwo plus two :: 4");
    let path = l.goal("test");
    l.ok(&["record", "test", "q1", "skip"]);
    assert_eq!(
        l.ok(&["order", "test", "--kind", "probe"])["node"]["id"],
        "q1"
    );
    l.ok(&["record", "test", "q2", "pass"]);
    let mut goal: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    goal["nodes"][0]["probe"] = json!("What is the sum of one and one?");
    goal["edges"] = json!([{
        "from":"q1", "to":"q2", "type":"requires", "strength":1,
        "confidence":1, "provenance":"user", "reason":"Start with ones"
    }]);
    fs::write(&path, goal.to_string()).unwrap();
    assert_eq!(
        l.ok(&["validate", "test"])["report"]["reopened"],
        json!(["q2"])
    );
    assert!(l
        .error(&["order", "test", "--kind", "probe"])
        .contains("none needs rewriting"));
    let first = l.ok(&["ask", "test"]);
    assert_eq!(first["asked_so_far"], 0);
    assert_eq!(first["probe"], goal["nodes"][0]["probe"]);
    l.ok(&["record", "test", "q1", "pass"]);
    let second = l.ok(&["ask", "test"]);
    assert_eq!(second["asked_so_far"], 1);
    assert_eq!(second["ask"], "q2");
    let saved: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(saved["state"]["evidence"].as_array().unwrap().len(), 3);
}

#[test]
fn counts_exclude_retired_topics_even_before_validation() {
    let l = Learner::new();
    l.pairs("One plus one :: 2");
    let path = l.goal("test");
    let mut goal: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    goal["state"]["known"] = json!(["old"]);
    goal["state"]["unknown"] = json!(["also_old"]);
    fs::write(&path, goal.to_string()).unwrap();
    let seeded = l.ok(&["seed", "test", "--known", "q1"]);
    assert_eq!(seeded["known"], 0);
    assert_eq!(seeded["unknown"], 0);
    assert_eq!(seeded["remaining"], 1);
    let pass = l.ok(&["record", "test", "q1", "pass"]);
    assert_eq!(pass["resolved_known"], 1);
    for response in [pass, l.ok(&["ask", "test"])] {
        assert_eq!(response["known"], 1);
        assert_eq!(response["unknown"], 0);
    }
}

#[test]
fn recent_activity_retention_keeps_seven_recaps_and_no_private_answers() {
    let l = Learner::new();
    l.pairs("State the rule :: secret-key");
    for i in 0..9 {
        l.ok(&["next", "test", "--new", "--mode", "extra", "--size", "1"]);
        let answer = if i % 2 == 0 {
            "secret-key"
        } else {
            "a wrong guess"
        };
        l.ok(&["next", "test", "--answer", answer, "--note", "private note"]);
        l.ok(&["next", "test", "--continue"]);
    }
    let map = l.ok(&["topics", "test"]);
    assert_eq!(map["sessions"], 9);
    let recent = map["recent"].as_array().unwrap();
    assert_eq!(recent.len(), 7);
    assert_eq!(recent[0]["results"][0]["prompt"], "State the rule");
    assert_eq!(recent[0]["results"][0]["result"], "correct");
    assert_eq!(recent[1]["results"][0]["result"], "missed");
    for text in ["secret-key", "a wrong guess", "private note"] {
        assert!(!map.to_string().contains(text));
    }
    let overview = l.ok(&["overview", "test"]);
    assert!(overview["last"].get("results").is_none());
    assert_eq!(overview["last"]["correct"], 1);
    let log: Value =
        serde_json::from_slice(&fs::read(l.goal("test").with_extension("session.json")).unwrap())
            .unwrap();
    assert_eq!(log["history"][0]["correct"], 1);
    assert_eq!(log["history"][1]["missed"], 1);
    assert!(log["history"][1].get("results").is_none());
    assert!(log["history"][2]["results"].is_array());
}

#[test]
fn a_miss_outside_the_session_cannot_bypass_the_active_prompts_prerequisite() {
    let l = Learner::new();
    l.pairs("One plus one :: 2\nTwo plus two :: 4");
    let path = l.goal("test");
    let mut goal: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    goal["edges"] = json!([{
        "from":"q1", "to":"q2", "type":"requires", "strength":1,
        "confidence":1, "provenance":"user", "reason":"Start with ones"
    }]);
    fs::write(&path, goal.to_string()).unwrap();
    l.ok(&["practice", "test", "q1", "1"]);
    let active = l.ok(&["next", "test", "--topic", "q2"]);
    assert_eq!(active["prompt"]["id"], "q2");
    l.ok(&["next", "test", "--draft", "4"]);
    l.ok(&["practice", "test", "q1", "0"]);
    assert!(l
        .error(&["next", "test", "--answer", "4"])
        .contains("locked"));
    let blocked = l.ok(&["next", "test"]);
    assert_eq!(blocked["phase"], "changed");
    assert_eq!(blocked["draft"], "4");
    assert_eq!(blocked["summary"]["activities"], 0);
    l.ok(&["practice", "test", "q1", "1"]);
    let restored = l.ok(&["next", "test"]);
    assert_eq!(restored["phase"], "question");
    assert_eq!(restored["draft"], "4");
    assert_eq!(
        l.ok(&["next", "test", "--answer", "4"])["credit"]["score"],
        1.0
    );
}

#[test]
fn only_proven_objectives_relax_a_partial_prerequisite() {
    let l = Learner::new();
    let mut course = l.ok(&["schema", "--study", "--sample", "algorithms"]);
    let file = l.root().join("partial.json");
    let answer = course["items"][1]["answer"].as_str().unwrap().to_owned();
    for (name, needs) in [
        ("all", json!([])),
        ("part", json!([0])),
        ("rest", json!([1, 2])),
    ] {
        course["edges"][0]["needs_goals"] = needs;
        fs::write(&file, course.to_string()).unwrap();
        l.ok(&["init", name, "--from", file.to_str().unwrap()]);
        l.ok(&["next", name, "--size", "2"]);
        l.ok(&["next", name, "--continue"]);
        let graded = l.ok(&["next", name, "--answer", &answer]);
        assert_eq!(graded["credit"]["demonstrated"], false);
        assert!(graded["credit"]["mastery"].as_f64().unwrap() < 1.);
        l.ok(&["next", name, "--continue"]);
        let open = name == "part";
        let map = l.ok(&["topics", name]);
        assert_eq!(map["topics"][0]["completed"], 1);
        assert_eq!(
            map["topics"][1]["requires"].as_array().unwrap().is_empty(),
            open
        );
        assert_eq!(
            l.ok(&["fringe", name])["ready_for"]
                .as_array()
                .unwrap()
                .contains(&json!("find_pair")),
            open
        );
        assert_eq!(
            l.ok(&["session", name])["practisable"]
                .as_array()
                .unwrap()
                .contains(&json!("find_pair")),
            open
        );
        let plan = l.ok(&["plan", name, "find_pair"]);
        assert_eq!(
            plan["plan"].as_array().unwrap().contains(&json!("trace")),
            !open
        );
        assert_eq!(l.ok(&["overview", name])["inventory"]["demonstrated"], 0);
        if !open {
            assert!(l
                .error(&["next", name, "--new", "--topic", "find_pair"])
                .contains("trace"));
        }
    }
    course["edges"][0]["needs_goals"] = json!([3]);
    fs::write(&file, course.to_string()).unwrap();
    assert!(l
        .error(&["init", "bad", "--from", file.to_str().unwrap()])
        .contains("needs_goals"));
    course["edges"][0]["needs_goals"] = json!([]);
    course["nodes"][0]["checkpoints"][0] = json!("trace-example");
    fs::write(&file, course.to_string()).unwrap();
    assert!(l
        .error(&["init", "bad", "--from", file.to_str().unwrap()])
        .contains("checkpoint"));
}

#[test]
fn the_tutor_plan_finds_fresh_questions_and_ignores_removed_review_dates() {
    let l = Learner::new();
    l.pairs("茶 :: tea");
    l.ok(&["next", "test"]);
    l.ok(&["next", "test", "--answer", "tea"]);
    l.ok(&["next", "test", "--continue"]);
    assert_eq!(l.ok(&["session", "test"])["session"], json!([]));
    let file = l.root().join("fresh.json");
    fs::write(
        &file,
        r#"[{"id":"another","node":"q1","prompt":"tea","kind":"recall","answers":["茶"]}]"#,
    )
    .unwrap();
    l.ok(&["add", "test", "--from", file.to_str().unwrap()]);
    assert_eq!(
        l.ok(&["session", "test", "--size", "2"])["session"],
        json!(["q1", "q1"])
    );
    assert_eq!(
        l.ok(&["order", "test", "--kind", "study"])["node"]["id"],
        "q1"
    );
    assert_eq!(l.ok(&["next", "test", "--new"])["prompt"]["id"], "another");
    l.ok(&["next", "test", "--answer", "茶"]);
    l.ok(&["next", "test", "--continue"]);
    let goal = l.goal("test");
    let path = benkyou::store::fluency_path(&goal);
    let mut f = benkyou::store::load_fluencies(&path).unwrap();
    f.get_mut("q1").unwrap().history[0].scheduled = Some(1);
    benkyou::store::save_fluencies(&path, &f).unwrap();
    assert_eq!(l.ok(&["session", "test"])["focus"], "q1");
    let mut material = l.ok(&["export", "test"]);
    material["items"].as_array_mut().unwrap().remove(0);
    fs::write(goal, material.to_string()).unwrap();
    assert_eq!(l.ok(&["session", "test"])["practisable"], json!([]));
    assert_eq!(l.ok(&["overview", "test"])["inventory"]["due"], 0);
    let listing = l.ok(&["goals"]);
    assert_eq!(listing["goals"][0]["inventory"]["due"], 0);
    assert_eq!(listing["goals"][0]["due"], 1);
    assert!(l
        .error(&["order", "test", "--kind", "study"])
        .contains("--node"));
    assert_eq!(
        l.ok(&["order", "test", "--kind", "study", "--node", "q1"])["node"]["id"],
        "q1"
    );
}

#[test]
fn helpful_topics_change_order_but_never_block_explicit_practice() {
    let l = Learner::new();
    l.pairs("Advanced :: 2\nBasic :: 1");
    let mut course = l.ok(&["export", "test"]);
    course["edges"] = json!([{"from":"q2","to":"q1","type":"helps","strength":0.5,
        "reason":"Helpful background","confidence":0.9,"provenance":"user"}]);
    fs::write(l.goal("test"), course.to_string()).unwrap();
    assert_eq!(l.ok(&["session", "test"])["focus"], "q2");
    assert_eq!(l.ok(&["next", "test"])["prompt"]["id"], "q2");
    l.ok(&["next", "test", "--finish"]);
    assert_eq!(
        l.ok(&["next", "test", "--new", "--topic", "q1"])["prompt"]["id"],
        "q1"
    );
}

#[test]
fn spelling_confirmation_is_durable_ungraded_and_available_only_once() {
    let l = Learner::new();
    l.pairs("Coffee in pinyin :: kāfēi\nCapital of Canada :: Ottawa");
    let first = l.ok(&["next", "test"]);
    let confirm = l.ok(&["next", "test", "--answer", "kafei"]);
    assert_eq!(confirm["phase"], "question");
    assert!(confirm["prompt"]["spelling_check"].is_string());
    assert!(!confirm.to_string().contains("kāfēi"));
    assert!(confirm["credit"].is_null());
    assert_eq!(confirm["summary"], first["summary"]);
    assert_eq!(l.ok(&["topics", "test"])["topics"][0]["attempts"], 0);
    assert_eq!(l.ok(&["next", "test"]), confirm);
    assert_eq!(
        l.ok(&["next", "test", "--answer", "kāfēi"])["credit"]["score"],
        1.
    );
    l.ok(&["next", "test", "--continue"]);
    l.ok(&["next", "test", "--answer", "Ottwaa"]);
    let wrong = l.ok(&["next", "test", "--answer", "Ottawae"]);
    assert_eq!(wrong["credit"]["score"], 0.);
    assert_eq!(wrong["summary"]["missed"], 1);
    assert_eq!(wrong["prompt"]["answer_key"], "Ottawa");
}

#[test]
fn an_untimed_warmup_cannot_certify_a_timed_drill() {
    for kind in ["skill", "tool"] {
        let l = Learner::new();
        l.pairs("Six times eight :: 48");
        let mut course = l.ok(&["export", "test"]);
        course["nodes"][0]["kind"] = json!(kind);
        course["nodes"][0]["gradable"] = json!(true);
        course["items"].as_array_mut().unwrap().push(json!({
            "kind":"fluency","id":"timed","node":"q1","prompt":"8 × 6","answers":["48"],"target_ms":2000
        }));
        fs::write(l.goal("test"), course.to_string()).unwrap();
        assert_eq!(l.ok(&["next", "test"])["prompt"]["diagnostic"], true);
        let result = l.ok(&["next", "test", "--answer", "48"]);
        assert_eq!(result["credit"]["source"], "diagnostic");
        assert_eq!(result["inventory"]["demonstrated"], 0);
        assert_eq!(result["inventory"]["needs_practice"], json!([]));
        assert_eq!(l.ok(&["overview", "test"])["inventory"]["demonstrated"], 0);

        // The warm-up must neither enter the five-sample window nor prevent a real pass.
        for sample in 1..=5 {
            let drill = l.ok(&["next", "test", "--continue"]);
            assert_eq!(drill["prompt"]["id"], "timed");
            assert_eq!(drill["prompt"]["diagnostic"], false);
            if sample == 1 {
                assert_eq!(drill["prompt"]["drill"], Value::Null);
            }
            let credit =
                &l.ok(&["next", "test", "--answer", "48", "--response-ms", "900"])["credit"];
            assert_eq!(credit["drill"]["samples"], sample);
            assert_eq!(credit["demonstrated"], sample == 5);
        }
        assert_eq!(l.ok(&["overview", "test"])["inventory"]["demonstrated"], 1);
    }
}

#[test]
fn a_graded_calculation_is_already_a_checked_performance() {
    let l = Learner::new();
    l.pairs("placeholder :: unused");
    let mut course = l.ok(&["export", "test"]);
    course["nodes"][0]["kind"] = json!("skill");
    course["nodes"][0]["gradable"] = json!(true);
    course["items"] = json!([
        {"kind":"number","node":"q1","id":"density","value":2.5,"prompt":"Density of 10 g in 4 mL?", "unit":"g/mL"},
        {"kind":"self","node":"q1","id":"explain","prompt":"Explain the formula.","rubric":["I described the units."]}
    ]);
    fs::write(l.goal("test"), course.to_string()).unwrap();
    let first = l.ok(&["next", "test", "--size", "1"]);
    assert_eq!(first["inventory"]["needs_practice"], json!([]));
    assert_eq!(l.ok(&["agenda", "test"])["needs_practice"], json!([]));
    assert_eq!(
        l.ok(&["next", "test", "--answer", "2.5"])["credit"]["demonstrated"],
        true
    );
    assert_eq!(
        l.ok(&["next", "test", "--continue"])["follow_up"]["order"],
        "study"
    );
}

#[test]
fn timed_drills_require_recent_accuracy_and_speed_then_retire_until_extra_practice() {
    let l = Learner::new();
    l.pairs("7 × 8 :: 56");
    let file = l.goal("test");
    let mut course: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    course["items"][0]["kind"] = json!("fluency");
    course["items"][0]["target_ms"] = json!(2500);
    course["items"][0]["hint"] = json!("Double 28.");
    course["nodes"][0]["kind"] = json!("tool");
    course["nodes"][0]["gradable"] = json!(true);
    fs::write(file, course.to_string()).unwrap();
    let start = l.ok(&["next", "test"]);
    assert_eq!(start["prompt"]["timed_start"], true);
    assert_eq!(l.ok(&["next", "test"])["prompt"]["timed_start"], false);
    assert_eq!(l.ok(&["agenda", "test"])["needs_practice"], json!([]));
    l.error(&["next", "test", "--response-ms", "2"]);
    l.error(&["next", "test", "--answer", "56", "--response-ms", "0"]);
    let response = |ms| l.ok(&["next", "test", "--answer", "56", "--response-ms", ms]);
    l.ok(&["next", "test", "--hint"]);
    assert_eq!(response("10")["credit"]["drill"]["timed_correct"], 0);
    for ms in ["3500", "4500", "1000", "2500"] {
        l.ok(&["next", "test", "--continue"]);
        let slow = response(ms);
        assert_eq!(slow["credit"]["demonstrated"], false);
        assert_eq!(slow["inventory"]["due"], 1);
    }
    let d = &l.ok(&["next", "test"])["credit"]["drill"];
    assert_eq!(d["median_ms"], 3000);
    assert_eq!(d["timed_correct"], 4);
    assert_eq!(l.ok(&["agenda", "test"])["bottlenecks"], json!([]));
    l.ok(&["next", "test", "--continue"]);
    let wrong = l.ok(&["next", "test", "--answer", "54", "--response-ms", "1"]);
    assert_eq!(wrong["credit"]["demonstrated"], false);
    l.ok(&["next", "test", "--continue"]);
    let pass = response("1100");
    assert_eq!(pass["credit"]["drill"]["median_ms"], 1800);
    assert_eq!(pass["credit"]["drill"]["timed_correct"], 4);
    assert_eq!(pass["credit"]["demonstrated"], true);
    assert_eq!(pass["credit"]["due_day"], Value::Null);
    let done = l.ok(&["next", "test", "--continue"]);
    assert_eq!(done["phase"], "summary");
    assert_eq!(done["follow_up"]["order"], "study");
    assert_eq!(done["inventory"]["due"], 0);
    assert_eq!(done["inventory"]["waiting"], 0);
    l.ok(&["next", "test", "--new", "--mode", "extra"]);
    let missed = l.ok(&["next", "test", "--reveal"]);
    assert_eq!(missed["credit"]["demonstrated"], false);
    assert_eq!(missed["inventory"]["due"], 1);
    assert_eq!(l.ok(&["next", "test", "--continue"])["phase"], "question");
    assert_eq!(l.ok(&["next", "test", "--skip"])["phase"], "summary");
}

#[test]
fn drill_rounds_rotate_and_respect_the_session_limit() {
    let l = Learner::new();
    l.pairs("a :: a\nb :: b\nc :: c");
    l.ok(&["next", "test"]);
    l.error(&["next", "test", "--answer", "a", "--response-ms", "20"]);
    l.ok(&["next", "test", "--finish"]);
    let file = l.goal("test");
    let mut course: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for item in course["items"].as_array_mut().unwrap() {
        item["kind"] = json!("fluency");
        item["target_ms"] = json!(2000);
    }
    fs::write(file, course.to_string()).unwrap();
    let mut q = l.ok(&["next", "test", "--new", "--size", "7"]);
    for key in ["a", "b", "c", "a", "b", "c", "a"] {
        assert_eq!(q["prompt"]["prompt"], key);
        let a = l.ok(&["next", "test", "--answer", key]);
        assert_eq!(a["credit"]["drill"]["timed_correct"], 0);
        assert_eq!(a["credit"]["demonstrated"], false);
        q = l.ok(&["next", "test", "--continue"]);
    }
    assert_eq!(q["stop"], "activity_limit");
}

#[test]
fn text_import_preview_never_appends_partial_material() {
    let l = Learner::new();
    let text = l.root().join("notes.txt");
    let file = text.to_str().unwrap();
    fs::write(&text, "front,back\n\"How many arguments in f(x, y)?\",two").unwrap();
    l.ok(&["init", "notes", "--pairs", file, "--format", "csv"]);
    let before = fs::read(l.goal("notes")).unwrap();
    fs::write(&text, "Q: Correct\nA: yes\nQ: missing answer").unwrap();
    let error = l.error(&["add", "notes", "--pairs", file, "--format", "markdown"]);
    assert!(error.contains("line 3"));
    assert_eq!(fs::read(l.goal("notes")).unwrap(), before);
    fs::write(&text, "#separator:Tab\n#html:true\n<b>水</b>\twater\n").unwrap();
    l.ok(&["add", "notes", "--pairs", file, "--preview"]);
    assert_eq!(fs::read(l.goal("notes")).unwrap(), before);
    l.ok(&["add", "notes", "--pairs", file]);
    let exported = l.ok(&["export", "notes"]);
    assert_eq!(exported["items"][1]["prompt"], "水");
    l.error(&["init", "invalid", "--sample", "mandarin", "--format", "csv"]);
    l.error(&["init", "invalid", "--pairs", file, "--format", "xlsx"]);
}

#[test]
fn import_rules_apply_to_each_question_without_rewriting_earlier_answers() {
    let l = Learner::new();
    let text = l.root().join("notes.csv");
    let file = text.to_str().unwrap();
    fs::write(&text, "Front,Back\nCobalt,Co\nCalcium,Ca\n").unwrap();
    for ms in ["99", "60001", "1.5"] {
        l.error(&["init", "symbols", "--pairs", file, "--target-ms", ms]);
        assert!(!l.goal("symbols").exists());
    }
    l.error(&[
        "init",
        "symbols",
        "--sample",
        "chemistry",
        "--case-sensitive",
    ]);
    l.error(&["init", "symbols", "--from", file, "--target-ms", "2000"]);
    l.error(&["next", "symbols", "--case-sensitive"]);
    l.ok(&["init", "symbols", "--pairs", file, "--case-sensitive"]);
    let q = l.ok(&["next", "symbols"]);
    assert_eq!(q["prompt"]["case_sensitive"], true);
    let answer = l.ok(&["next", "symbols", "--answer", "CO"]);
    assert_eq!(answer["credit"]["score"], 0.);
    fs::write(&text, "Front,Back\nSodium,Na\nPotassium,K\n").unwrap();
    let args = [
        "add",
        "symbols",
        "--pairs",
        file,
        "--target-ms",
        "2200",
        "--case-sensitive",
    ];
    let before = fs::read(l.goal("symbols")).unwrap();
    let mut preview = args.to_vec();
    preview.push("--preview");
    assert_eq!(l.ok(&preview)["added_items"], 2);
    assert_eq!(fs::read(l.goal("symbols")).unwrap(), before);
    l.ok(&args);
    let course = l.ok(&["export", "symbols"]);
    assert_eq!(course["items"][0]["kind"], "recall");
    for i in 2..4 {
        let item = &course["items"][i];
        assert_eq!(item["kind"], "fluency");
        assert_eq!(item["target_ms"], 2200);
        assert_eq!(item["case_sensitive"], true);
        assert_eq!(course["nodes"][i]["id"], item["node"]);
        assert_eq!(course["nodes"][i]["kind"], "tool");
        assert_eq!(course["nodes"][i]["gradable"], true);
    }
    assert_eq!(l.ok(&["next", "symbols"])["credit"], answer["credit"]);
    assert_eq!(l.ok(&["agenda", "symbols"])["needs_practice"], json!([]));
}

#[test]
fn a_portable_course_rechecks_exact_bytes_for_a_new_learner() {
    if support::sandbox().is_none() {
        return;
    }
    let author = Learner::new();
    author.ok(&["init", "python", "--sample", "algorithms"]);
    author.ok(&["practice", "python", "trace", "1"]);
    let work = author.ok(&["next", "python", "--topic", "find_pair"]);
    author.ok(&["next", "python", "--note", "private plan"]);
    let path = Path::new(work["prompt"]["code"]["workspace"].as_str().unwrap());
    fs::write(path.join("solution.py"), "# private answer").unwrap();
    let package = author.ok(&["export", "python", "--bundle"]);
    let raw = package.to_string();
    for private in [
        "private plan",
        "private answer",
        "attestations.jsonl",
        ".gate.json",
        "builtin:pair",
    ] {
        assert!(!raw.contains(private), "{private}");
    }
    assert_eq!(package["exercises"].as_array().unwrap().len(), 2);
    let file = author.root().join("transfer.bundle.json");
    fs::write(&file, &raw).unwrap();
    let l = Learner::new();
    let import = ["init", "copy", "--bundle", file.to_str().unwrap()];
    let result = l.ok(&import);
    assert_eq!(result["study"]["inventory"]["demonstrated"], 0);
    assert_eq!(l.ok(&["notes", "copy"]), json!([]));
    assert_eq!(l.ok(&["items"])["items"].as_array().unwrap().len(), 2);
    let again = l.ok(&["export", "copy", "--bundle"]);
    assert_eq!(again["exercises"], package["exercises"]);
    l.error(&import);
    l.ok(&["practice", "copy", "trace", "1"]);
    let q = l.ok(&["next", "copy", "--topic", "find_pair"]);
    let work = Path::new(q["prompt"]["code"]["workspace"].as_str().unwrap());
    assert!(work.starts_with(l.root()));
    fs::write(work.join("solution.py"), PAIR_SOLUTION).unwrap();
    let result = l.ok(&["next", "copy", "--submit"]);
    assert_eq!(result["credit"]["demonstrated"], true);
}

#[test]
fn a_bundle_rejects_bad_paths_foreign_verdicts_and_bad_references_before_execution() {
    let l = Learner::new();
    l.ok(&["init", "python", "--sample", "algorithms"]);
    let package = l.ok(&["export", "python", "--bundle"]);
    let path = l.root().join("unsafe.json");
    let import = ["init", "copy", "--bundle", path.to_str().unwrap()];
    let reject = |value: &Value| {
        fs::write(&path, value.to_string()).unwrap();
        let error = l.error(&import);
        assert!(!l.goal("copy").exists());
        assert!(l.ok(&["items"])["items"].as_array().unwrap().is_empty());
        error
    };
    for name in [
        "../bad",
        "/absolute",
        "setup/../x",
        "setup/./x",
        "setup//x",
        "setup\\evil",
        "setup",
        ".gate.json",
        "meta.json",
    ] {
        let mut corrupt = package.clone();
        corrupt["exercises"][1]["files"][0]["path"] = json!(name);
        let error = reject(&corrupt);
        assert!(
            error.contains("path") || error.contains("filename"),
            "{error}"
        );
    }
    let mut corrupt = package.clone();
    corrupt["exercises"][1]["files"][0]["text"] = json!("different bytes");
    assert!(reject(&corrupt).contains("digest mismatch"));
    let mut corrupt = package.clone();
    corrupt["exercises"][0]["attestation"] = json!({"passed":true});
    assert!(reject(&corrupt).contains("unknown field"));
    let mut corrupt = package.clone();
    corrupt["exercises"][0]["files"][1] = package["exercises"][0]["files"][0].clone();
    assert!(reject(&corrupt).contains("duplicate"));
    let mut corrupt = package.clone();
    corrupt["exercises"][0] = package["exercises"][1].clone();
    assert!(reject(&corrupt).contains("duplicate"));
    let mut corrupt = package.clone();
    corrupt["course"]["items"][4]["node"] = json!("trace");
    assert!(reject(&corrupt).contains("expected exercise"));
    fs::write(&path, package.to_string()).unwrap();
    l.error(&["init", "copy", "--from", path.to_str().unwrap()]);
    l.error(&[
        "init",
        "copy",
        "--unsafe-host",
        "--bundle",
        path.to_str().unwrap(),
    ]);
}

#[test]
fn local_gate_rejects_a_broken_reference_even_with_matching_hashes_and_no_partial_deposit() {
    if support::sandbox().is_none() {
        return;
    }
    let l = Learner::new();
    l.ok(&["init", "python", "--sample", "algorithms"]);
    let mut bundle = l.ok(&["export", "python", "--bundle"]);
    let dir = l.root().join("broken");
    let source = &mut bundle["exercises"][1];
    let before = source["digest"].clone();
    for entry in source["files"].as_array_mut().unwrap() {
        let name = entry["path"].as_str().unwrap().to_owned();
        if name == "solution/solve.sh" {
            entry["text"] = json!("exit 0\n");
        }
        let path = dir.join(&name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, entry["text"].as_str().unwrap()).unwrap();
    }
    let digest = benkyou::digest::exercise_digest(&dir).unwrap();
    source["digest"] = json!(digest);
    for item in bundle["course"]["items"].as_array_mut().unwrap() {
        if item["exercise"] == before {
            item["exercise"] = json!(digest);
        }
    }
    let path = l.root().join("broken.json");
    fs::write(&path, bundle.to_string()).unwrap();
    assert!(l
        .error(&["init", "fresh", "--bundle", path.to_str().unwrap()])
        .contains("failed local validation"));
    assert!(!l.goal("fresh").exists());
    assert_eq!(l.ok(&["items"])["items"], json!([]));
}
