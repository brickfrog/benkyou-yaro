//! Arguments for the study room and its JSON counterpart.
use super::{json, open_browser, runner_image};
use benkyou::study::{self, Action, Course, Options, Request, Runner};
use benkyou::{serve, store};
use std::collections::BTreeMap;
use std::path::PathBuf;

const ANKI_MODES: &[&str] = &["--push", "--pull", "--use-anki", "--local"];
const TEXT_OPTIONS: &[&str] = &["--format", "--case-sensitive", "--target-ms"];
const SETTINGS: &[&str] = &["--size", "--minutes", "--mode", "--image", "--topic"];
const SWITCHES: &[&str] = &[
    "--preview",
    "--new",
    "--continue",
    "--skip",
    "--hint",
    "--reveal",
    "--run",
    "--submit",
    "--retry",
    "--finish",
    "--star",
    "--unstar",
    "--container",
    "--no-open",
];

#[derive(Default)]
struct Args {
    goal: Option<String>,
    flags: BTreeMap<String, String>,
}

impl Args {
    fn parse(cmd: &str, args: &[String]) -> Result<Self, String> {
        let mut parsed = Self::default();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            let name = arg.as_str();
            if !arg.starts_with("--") {
                if parsed.goal.replace(arg.clone()).is_some() {
                    return Err(format!("{cmd}: expected a single goal"));
                }
                continue;
            }
            let valid = match cmd {
                "add" | "init" if TEXT_OPTIONS.contains(&name) => true,
                "add" => matches!(name, "--from" | "--pairs" | "--preview"),
                "anki" => ANKI_MODES.contains(&name) || matches!(name, "--deck" | "--anki-addr"),
                "export" => name == "--bundle",
                "init" => matches!(
                    name,
                    "--sample"
                        | "--from"
                        | "--pairs"
                        | "--title"
                        | "--bundle"
                        | "--container"
                        | "--image"
                ),
                "study" => {
                    SETTINGS.contains(&name)
                        || matches!(name, "--no-open" | "--port" | "--container")
                }
                "next" => {
                    SETTINGS.contains(&name)
                        || (SWITCHES.contains(&name) && !matches!(name, "--no-open" | "--preview"))
                        || matches!(
                            name,
                            "--answer"
                                | "--response-ms"
                                | "--rate"
                                | "--revision"
                                | "--draft"
                                | "--note"
                        )
                }
                _ => false,
            };
            if !valid {
                return Err(format!("{cmd}: unknown option {name}"));
            }
            let value = if SWITCHES.contains(&name)
                || name == "--case-sensitive"
                || (cmd == "anki" && ANKI_MODES.contains(&name))
                || (cmd == "export" && name == "--bundle")
            {
                String::new()
            } else {
                it.next()
                    .ok_or_else(|| format!("{cmd}: {name} needs a value"))?
                    .clone()
            };
            if parsed.flags.insert(arg.clone(), value).is_some() {
                return Err(format!("duplicate {name}"));
            }
        }
        if !parsed.has("--pairs") {
            if let Some(name) = TEXT_OPTIONS.iter().find(|name| parsed.has(name)) {
                return Err(format!("{name} applies to --pairs FILE"));
            }
        }
        Ok(parsed)
    }
    fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }
    fn get(&self, name: &str) -> Option<String> {
        self.flags.get(name).cloned()
    }
    fn goal(&self) -> Result<&str, String> {
        self.goal
            .as_deref()
            .ok_or_else(|| "missing goal".to_string())
    }
    fn path(&self) -> Result<PathBuf, String> {
        store::goal_path(self.goal()?)
    }
    fn options(&self) -> Result<Options, String> {
        let mut opts = Options::default();
        if let Some(m) = self.get("--minutes") {
            opts.minutes = m
                .parse()
                .map_err(|_| "--minutes needs a positive integer")?;
        }
        if let Some(n) = self.get("--size") {
            opts.size = n.parse().map_err(|_| "--size needs a positive integer")?;
        }
        if let Some(id) = self.get("--topic") {
            opts.topic = Some(id);
            opts.mode = study::Mode::Extra;
        }
        if let Some(m) = self.get("--mode") {
            opts.mode = serde_json::from_value(m.into())
                .map_err(|_| "--mode expects mix, review or extra")?;
        }
        opts.validate()?;
        Ok(opts)
    }
    fn anki(&self) -> Result<String, String> {
        use study::CardSync;
        let options: Vec<_> = ANKI_MODES.iter().copied().filter(|f| self.has(f)).collect();
        let mode = match options.as_slice() {
            [] => CardSync::Preview,
            ["--push"] => CardSync::Push,
            ["--pull"] => CardSync::Pull,
            ["--use-anki"] => CardSync::UseAnki,
            ["--local"] => CardSync::Local,
            _ => return Err("choose only one of --push, --pull, --use-anki or --local".into()),
        };
        let addr = self
            .get("--anki-addr")
            .or_else(|| std::env::var("BENKYOU_ANKI_ADDR").ok())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| benkyou::anki::DEFAULT_ADDR.to_owned());
        let report = study::anki(&self.path()?, mode, self.get("--deck"), &addr)?;
        if report["failed"].as_array().is_some_and(|v| !v.is_empty()) {
            println!("{}", json(&report)?);
            return Err("some Anki notes could not be written".into());
        }
        json(&report)
    }

    fn import(&self, title: &str, file: &str) -> Result<Course, String> {
        let format = match self.get("--format") {
            Some(name) => serde_json::from_value(name.into())
                .map_err(|_| "--format expects auto, pairs, csv, tsv, markdown or anki")?,
            None => study::TextFormat::Auto,
        };
        let options = study::TextOptions {
            format,
            case_sensitive: self.has("--case-sensitive"),
            target_ms: self
                .get("--target-ms")
                .map(|ms| {
                    ms.parse()
                        .map_err(|_| "--target-ms needs a whole number of milliseconds")
                })
                .transpose()?,
        };
        let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        options
            .course(title, &text)
            .map_err(|e| format!("{file}: {e}"))
    }
    fn init(&self, runner: &Runner) -> Result<String, String> {
        let name = self.goal()?;
        let read = |file: &str| std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"));
        if let Some(file) = self.get("--bundle") {
            if self.has("--from") || self.has("--pairs") || self.has("--sample") {
                return Err("init: --bundle must be the only input".into());
            }
            let mut package: study::Bundle =
                serde_json::from_str(&read(&file)?).map_err(|e| format!("{file}: {e}"))?;
            if let Some(title) = self.get("--title") {
                package.course.graph.goal.target = title;
            }
            let path = package.install(name, runner)?;
            return json(
                &serde_json::json!({"goal":name, "path":path, "study":study::overview(&path)?}),
            );
        }
        if self.has("--container") || self.has("--image") {
            return Err("init: runner options apply to --bundle imports".into());
        }
        let mut course = match (
            self.get("--sample"),
            self.get("--from"),
            self.get("--pairs"),
        ) {
            (Some(sample), None, None) => study::sample(&sample)?,
            (None, Some(file), None) => {
                serde_json::from_str::<Course>(&read(&file)?).map_err(|e| format!("{file}: {e}"))?
            }
            (None, None, Some(file)) => self.import(name, &file)?,
            _ => {
                return Err(
                    "init: choose one of --sample NAME, --from COURSE.json or --pairs FILE".into(),
                )
            }
        };
        if let Some(title) = self.get("--title") {
            course.graph.goal.target = title;
        }
        course.graph.state = Default::default();
        let path = course.create(name)?;
        json(&serde_json::json!({"goal":name, "path":path, "study":study::overview(&path)?}))
    }
    fn request(&self) -> Result<Request, String> {
        let mut choices = Vec::new();
        for (flag, action) in [
            ("--new", Action::New),
            ("--continue", Action::Continue),
            ("--skip", Action::Skip),
            ("--hint", Action::Hint),
            ("--reveal", Action::Reveal),
            ("--run", Action::Run),
            ("--submit", Action::Submit),
            ("--retry", Action::Retry),
            ("--finish", Action::Finish),
        ] {
            if self.has(flag) {
                choices.push(action);
            }
        }
        if let Some(answer) = self.get("--answer") {
            choices.push(Action::Answer { answer });
        }
        if let Some(rating) = self.get("--rate") {
            choices.push(Action::Rate {
                rating: serde_json::from_value(rating.into())
                    .map_err(|_| "--rate expects again, hard, good or easy")?,
            });
        }
        if choices.len() > 1 {
            return Err("use one study action at a time".into());
        }
        let mut req = Request::new(choices.pop().unwrap_or(Action::Open));
        req.revision = self.get("--revision");
        req.options = self.options()?;
        req.edits.response_ms = self
            .get("--response-ms")
            .map(|t| {
                t.parse::<u32>()
                    .map_err(|_| "--response-ms expects a positive whole number of milliseconds")
            })
            .transpose()?;
        req.edits.draft = self.get("--draft");
        req.edits.note = self.get("--note");
        req.edits.starred = match (self.has("--star"), self.has("--unstar")) {
            (true, true) => return Err("choose either --star or --unstar".into()),
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        };
        if req.edits.draft.is_some() || req.edits.note.is_some() || req.edits.starred.is_some() {
            if matches!(req.action, Action::Open) {
                req.action = Action::Save;
            }
            if matches!(req.action, Action::New) {
                return Err("start the session before saving edits".into());
            }
        }
        Ok(req)
    }
}

pub fn run(cmd: &str, args: &[String]) -> Result<String, String> {
    let a = Args::parse(cmd, args)?;
    let runner = Runner::new(
        a.has("--container"),
        a.get("--image").or_else(|| runner_image(&[])),
    );
    match cmd {
        "anki" => a.anki(),
        "add" => {
            let load =
                |name: &str| std::fs::read_to_string(name).map_err(|e| format!("{name}: {e}"));
            let addition = match (a.get("--from"), a.get("--pairs")) {
                (Some(file), None) => study::Addition::parse(&load(&file)?)?,
                (None, Some(file)) => {
                    study::Addition::from_builder(a.import("New questions", &file)?)?
                }
                _ => return Err("add: choose --from ITEMS.json or --pairs FILE".into()),
            };
            json(&addition.append(&a.path()?, a.has("--preview"))?)
        }
        "export" if a.has("--bundle") => json(&study::Bundle::export(&a.path()?)?),
        "export" => json(&study::export(&a.path()?)?),
        "init" => a.init(&runner),
        "next" => json(&study::act(&a.path()?, a.request()?, &runner)?),
        "overview" => json(&study::overview(&a.path()?)?),
        "notes" => json(&study::notebook(&a.path()?)?),
        "agenda" => json(&study::agenda(&a.path()?)?),
        "placement" => json(&study::placement(&a.path()?)?),
        "topics" => json(&study::topics(&a.path()?)?),
        "samples" => json(&study::samples()?),
        "study" => {
            let options = a.options()?;
            let selected = a.goal.as_ref().map(|_| a.path()).transpose()?;
            if options.topic.is_some() && selected.is_none() {
                return Err("study: pass a goal when choosing --topic".into());
            }
            if let Some(path) = &selected {
                if let Some(id) = &options.topic {
                    study::check_focus(path, id)?;
                } else {
                    study::overview(path)?;
                }
            }
            let port = a
                .get("--port")
                .map(|p| p.parse::<u16>())
                .transpose()
                .map_err(|_| "study: invalid port")?
                .unwrap_or(0);
            let server = serve::bind(port)?;
            let url = format!("http://127.0.0.1:{}/?t={}", server.port(), server.token());
            let app = study::web::App::new(selected, options, runner, server.shutdown_handle());
            println!("{url}");
            if !a.has("--no-open") {
                open_browser(&url);
            }
            server.run(move |req| app.handle(req))?;
            Ok(String::new())
        }
        _ => Err(format!("unknown study command {cmd}")),
    }
}
