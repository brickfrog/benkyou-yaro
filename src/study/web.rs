//! Loopback adapter. Browser requests select a stored goal name or the
//! single explicit file the user supplied at launch, never an arbitrary path.
use super::{
    act, notebook, overview, sample, samples, valid_name, Action, Addition, Course, Options,
    Request, Runner, TextFormat,
};
use crate::serve::{Request as Http, Response, ShutdownHandle};
use crate::store;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;

const PAGE: &str = concat!(
    include_str!("../../assets/study/index.html"),
    "<style>",
    include_str!("../../assets/study/style.css"),
    "</style></head>",
    "<body><main id=\"app\"></main><div id=\"notice\" role=\"alert\" hidden></div>",
    "<script>",
    include_str!("../../assets/study/app.js"),
    include_str!("../../assets/editor.js"),
    include_str!("../../assets/study/art.js"),
    include_str!("../../assets/study/format.js"),
    include_str!("../../assets/study/library.js"),
    include_str!("../../assets/study/agenda.js"),
    include_str!("../../assets/study/manage.js"),
    include_str!("../../assets/study/placement.js"),
    include_str!("../../assets/study/create.js"),
    include_str!("../../assets/study/session.js"),
    include_str!("../../assets/study/work.js"),
    "</script></body></html>"
);

pub struct App {
    selected: Option<PathBuf>,
    options: Options,
    runner: Runner,
    shutdown: ShutdownHandle,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Create {
    Sample {
        sample: String,
    },
    Bundle {
        bundle: Box<super::Bundle>,
        validate_code: bool,
    },
    Pairs {
        title: String,
        #[serde(flatten)]
        text: ImportText,
    },
    Course {
        course: Box<Course>,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Add {
    Pairs {
        #[serde(flatten)]
        text: ImportText,
    },
    Build {
        course: Box<Course>,
    },
    Course {
        course: Value,
    },
}

#[derive(Deserialize)]
struct ImportText {
    pairs: String,
    #[serde(default)]
    format: TextFormat,
}

impl ImportText {
    fn course(self, title: &str) -> Result<Course, String> {
        Course::from_text(title, &self.pairs, self.format)
    }
}

impl App {
    pub fn new(
        selected: Option<PathBuf>,
        options: Options,
        runner: Runner,
        shutdown: ShutdownHandle,
    ) -> Self {
        Self {
            selected,
            options,
            runner,
            shutdown,
        }
    }

    fn resolve(&self, key: &str) -> Result<PathBuf, String> {
        if key == "selected" {
            return self
                .selected
                .clone()
                .ok_or_else(|| "no file selected".into());
        }
        let name = key.strip_prefix("goal/").ok_or("invalid goal key")?;
        valid_name(name)?;
        let path = store::goal_path(name)?;
        if !path.is_file() || path.is_symlink() {
            return Err(format!("no stored goal named {name}"));
        }
        Ok(path)
    }

    fn library(&self) -> Result<Value, String> {
        let mut rows = vec![];
        let mut direct = None;
        for name in store::list_goals()? {
            let key = format!("goal/{name}");
            let info = self.resolve(&key).and_then(|p| {
                if self.selected.as_ref().is_some_and(|s| s == &p) {
                    direct = Some(key.clone());
                }
                overview(&p)
            });
            let mut row = info.unwrap_or_else(|e| json!({"error":e}));
            row["key"] = json!(key);
            row["name"] = json!(name);
            rows.push(row);
        }
        if let Some(path) = self
            .selected
            .as_ref()
            .filter(|p| direct.is_none() && p.is_file())
        {
            let mut row = overview(path)?;
            row["key"] = json!("selected");
            row["name"] = json!(path.file_stem().unwrap_or_default().to_string_lossy());
            rows.insert(0, row);
            direct = Some("selected".to_string());
        }
        Ok(
            json!({"goals":rows,"has_trash":super::trash::has_backups(), "samples":samples()?,"options":self.options,"selected":direct}),
        )
    }

    fn slug(title: &str) -> Result<String, String> {
        let mut slug: String = title
            .to_lowercase()
            .chars()
            .take(42)
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        slug = slug
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        if slug.is_empty() {
            slug = "study".to_string();
        }
        if store::goal_path(&slug)?.exists() {
            slug = format!("{slug}-{}", &store::nonce()?[..8]);
        }
        Ok(slug)
    }

    fn create(&self, request: Create) -> Result<Value, String> {
        let (mut course, title) = match request {
            Create::Bundle {
                bundle,
                validate_code,
            } => {
                if !validate_code {
                    return Err("confirm local validation to import a code bundle".into());
                }
                let slug = Self::slug(&bundle.course.graph.goal.id)?;
                bundle.install(&slug, &self.runner)?;
                return Ok(json!({"key":format!("goal/{slug}"),"name":slug}));
            }
            Create::Sample { sample: name } => (sample(&name)?, name),
            Create::Pairs { title, text } => (text.course(&title)?, title),
            Create::Course { course } => {
                let title = course.graph.goal.id.clone();
                (*course, title)
            }
        };
        // This is a fresh copy of material. Never import someone else's scores.
        course.graph.state = Default::default();
        let slug = Self::slug(&title)?;
        course.create(&slug)?;
        Ok(json!({"key":format!("goal/{slug}"),"name":slug}))
    }

    fn api(&self, http: &Http) -> Result<Value, String> {
        let key = || {
            http.query
                .get("goal")
                .ok_or_else(|| "missing goal".to_string())
                .and_then(|k| self.resolve(k))
        };
        match (http.method.as_str(), http.path.as_str()) {
            ("GET", "/api/library") => self.library(),
            ("GET", "/api/exercises") => super::coding::catalog(),
            ("GET", "/api/notes") => notebook(&key()?),
            ("GET", "/api/agenda") => super::agenda(&key()?),
            ("GET", "/api/placement") => super::placement(&key()?),
            ("POST", "/api/placement") => super::placement::interview(
                &key()?,
                Some(
                    serde_json::from_slice(&http.body)
                        .map_err(|e| format!("invalid placement action: {e}"))?,
                ),
            ),
            ("GET", "/api/editor") => super::manage::editor(&key()?),
            ("GET", "/api/trash") => Ok(json!(super::trash::list()?)),
            ("POST", "/api/restore") => {
                #[derive(Deserialize)]
                struct Restore {
                    id: String,
                }
                let req: Restore = serde_json::from_slice(&http.body).map_err(|e| e.to_string())?;
                super::trash::restore(&req.id)
            }
            ("POST", "/api/manage") => {
                let req: super::manage::Request =
                    serde_json::from_slice(&http.body).map_err(|e| format!("invalid edit: {e}"))?;
                let stored = http.query.get("goal").and_then(|k| k.strip_prefix("goal/"));
                let path = key()?;
                if path.is_symlink() {
                    return Err("cannot edit a linked goal".into());
                }
                super::manage::apply(&path, req, stored)
            }
            ("GET", "/api/topics") => super::topics(&key()?),
            ("GET", "/api/bundle") => {
                serde_json::to_value(super::Bundle::export(&key()?)?).map_err(|e| e.to_string())
            }
            ("GET", "/api/export") => {
                serde_json::to_value(super::export(&key()?)?).map_err(|e| e.to_string())
            }
            ("POST", "/api/preview-text") => {
                let text: ImportText =
                    serde_json::from_slice(&http.body).map_err(|e| e.to_string())?;
                let course = text.course("Preview")?;
                Ok(
                    json!({"count":course.items.len(),"items":course.items.iter().take(3).collect::<Vec<_>>()}),
                )
            }
            ("POST", "/api/add") => {
                let payload: Add = serde_json::from_slice(&http.body)
                    .map_err(|e| format!("invalid addition: {e}"))?;
                let extra = match payload {
                    Add::Pairs { text } => Addition::from_builder(text.course("New questions")?)?,
                    Add::Build { course } => Addition::from_builder(*course)?,
                    Add::Course { course } => Addition::parse(&course.to_string())?,
                };
                extra.append(&key()?, false)
            }
            ("POST", "/api/create") => self.create(
                serde_json::from_slice(&http.body).map_err(|e| format!("invalid material: {e}"))?,
            ),
            ("POST", "/api/study") => {
                let req: Request = serde_json::from_slice(&http.body)
                    .map_err(|e| format!("invalid action: {e}"))?;
                if !matches!(req.action, Action::Open | Action::New) && req.revision.is_none() {
                    return Err("missing revision. Reload your session".into());
                }
                act(&key()?, req, &self.runner)
            }
            ("POST", "/api/done") => {
                self.shutdown.shutdown();
                Ok(json!({"ok":true}))
            }
            _ => Err("unknown route".to_string()),
        }
    }

    pub fn handle(&self, http: &Http) -> Response {
        if http.method == "GET" && matches!(http.path.as_str(), "/" | "/index.html") {
            return Response::html(PAGE);
        }
        match self.api(http) {
            Ok(v) => Response::json(200, v.to_string().into_bytes()),
            Err(message) => Response::error(400, &message),
        }
    }
}
