//! Study material lives in a goal's optional "items" array. Only the prompt
//! projection leaves the engine before an answer is committed.
use crate::graph::{Goal, Graph, Kind, Node, Provenance};
use crate::{digest, store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Course {
    #[serde(flatten)]
    pub graph: Graph,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing, rename = "_archived")]
    pub(super) archived: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub node: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(flatten)]
    pub format: Format,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Format {
    Lesson {
        body: String,
    },
    Recall {
        answers: Vec<String>,
        #[serde(default)]
        case_sensitive: bool,
    },
    Fluency {
        answers: Vec<String>,
        target_ms: u32,
        #[serde(default)]
        case_sensitive: bool,
    },
    Choice {
        choices: Vec<String>,
        answer: String,
    },
    Number {
        value: f64,
        #[serde(default)]
        tolerance: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    Sequence {
        parts: Vec<String>,
        #[serde(default = "space")]
        separator: String,
    },
    #[serde(rename = "self")]
    SelfCheck {
        rubric: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sample: Option<String>,
    },
    Code {
        exercise: String,
    },
}

fn space() -> String {
    " ".into()
}

fn nonempty(list: &[String]) -> bool {
    !list.is_empty() && list.iter().all(|s| !s.trim().is_empty())
}

fn normalize(text: &str, case_sensitive: bool) -> String {
    let s: String = text.nfc().collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if case_sensitive {
        s
    } else {
        s.to_lowercase()
    }
}

impl Item {
    pub fn kind(&self) -> &'static str {
        match self.format {
            Format::Lesson { .. } => "lesson",
            Format::Recall { .. } => "recall",
            Format::Fluency { .. } => "fluency",
            Format::Choice { .. } => "choice",
            Format::Number { .. } => "number",
            Format::Sequence { .. } => "sequence",
            Format::SelfCheck { .. } => "self",
            Format::Code { .. } => "code",
        }
    }

    pub(super) fn cost(&self) -> u32 {
        self.seconds.unwrap_or(match self.format {
            Format::Lesson { .. } => 60,
            Format::Fluency { target_ms, .. } => 3 + target_ms.div_ceil(1000),
            Format::Recall { .. } | Format::Choice { .. } => 30,
            Format::Number { .. } | Format::Sequence { .. } => 75,
            Format::SelfCheck { .. } => 120,
            Format::Code { .. } => 600,
        })
    }

    pub(super) fn key(&self) -> String {
        match &self.format {
            Format::Code { exercise } => super::coding::key(exercise),
            _ => format!("study:{}", self.id),
        }
    }

    pub(super) fn fingerprint(&self) -> String {
        digest::hash(&serde_json::to_vec(self).expect("validated study material"))
    }

    fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty()
            || self.prompt.trim().is_empty()
            || self.cost() == 0
            || self.cost() > 86_400
            || self.hint.as_ref().is_some_and(|h| h.trim().is_empty())
        {
            return Err(
                "expected an id, a prompt, an estimate of 1–86400 seconds and nonempty hints"
                    .into(),
            );
        }
        let valid = match &self.format {
            Format::Lesson { body } => !body.trim().is_empty(),
            Format::Recall { answers, .. } => nonempty(answers),
            Format::Fluency {
                answers, target_ms, ..
            } => (100..=60_000).contains(target_ms) && nonempty(answers),
            Format::Choice { choices, answer } => {
                nonempty(choices)
                    && choices.len() >= 2
                    && choices.contains(answer)
                    && choices
                        .iter()
                        .map(|c| normalize(c, true))
                        .collect::<BTreeSet<_>>()
                        .len()
                        == choices.len()
            }
            Format::Number {
                value,
                tolerance,
                unit,
            } => {
                value.is_finite()
                    && tolerance.is_finite()
                    && *tolerance >= 0.
                    && unit.as_ref().is_none_or(|s| !s.trim().is_empty())
            }
            Format::Sequence { parts, .. } => {
                nonempty(parts) && parts.len() >= 2 && parts.iter().any(|p| p != &parts[0])
            }
            Format::SelfCheck { rubric, .. } => nonempty(rubric),
            Format::Code { exercise } => super::coding::valid_key(exercise),
        };
        if valid {
            Ok(())
        } else {
            Err(format!(
                "invalid {} material, see `benkyou schema --study`",
                self.kind()
            ))
        }
    }

    /// No answer key, explanation, private rubric or hint text here.
    pub(super) fn present(&self, seed: &str) -> Value {
        let mut v = json!({
            "id": self.id, "node": self.node, "kind": self.kind(), "prompt": self.prompt,
            "seconds": self.cost(), "has_hint": self.hint.is_some(), "source": self.source,
        });
        match &self.format {
            Format::Lesson { body } => v["body"] = json!(body),
            Format::Choice { choices, .. } => v["choices"] = json!(shuffle(choices, seed)),
            Format::Sequence { parts, separator } => {
                let mut shuffled = shuffle(parts, seed);
                if &shuffled == parts {
                    shuffled.rotate_left(1);
                }
                v["parts"] = json!(shuffled);
                v["separator"] = json!(separator);
            }
            Format::Number { unit, .. } => v["unit"] = json!(unit),
            Format::Recall { case_sensitive, .. } => v["case_sensitive"] = json!(case_sensitive),
            Format::Fluency {
                case_sensitive,
                target_ms,
                ..
            } => {
                v["case_sensitive"] = json!(case_sensitive);
                v["target_ms"] = json!(target_ms);
            }
            _ => {}
        }
        v
    }

    pub(super) fn answer_key(&self) -> Option<String> {
        match &self.format {
            Format::Recall { answers, .. } | Format::Fluency { answers, .. } => {
                Some(answers.join("  /  "))
            }
            Format::Choice { answer, .. } => Some(answer.clone()),
            Format::Number { value, unit, .. } => Some(match unit {
                Some(unit) => format!("{value} {unit}"),
                None => value.to_string(),
            }),
            Format::Sequence { parts, separator } => Some(parts.join(separator)),
            Format::SelfCheck { sample, .. } => sample.clone(),
            _ => None,
        }
    }

    pub(super) fn check_spelling(&self, raw: &str) -> bool {
        let Format::Recall {
            answers,
            case_sensitive: false,
        } = &self.format
        else {
            return false;
        };
        let got = normalize(raw, false);
        answers
            .iter()
            .any(|a| super::spelling::close(&got, &normalize(a, false)))
    }

    /// An invalid input is different from an incorrect answer. Allow the
    /// learner to fix formatting before recording evidence.
    pub(super) fn check(&self, raw: &str) -> Result<bool, String> {
        let text = raw.trim();
        if text.is_empty() {
            return Err("enter an answer or use Show answer".into());
        }
        match &self.format {
            Format::Recall {
                answers,
                case_sensitive,
            }
            | Format::Fluency {
                answers,
                case_sensitive,
                ..
            } => {
                let candidate = normalize(text, *case_sensitive);
                Ok(answers
                    .iter()
                    .any(|s| normalize(s, *case_sensitive) == candidate))
            }
            Format::Choice { answer, choices } => {
                if !choices.iter().any(|s| s.trim() == text) {
                    return Err("choose one of the listed options".into());
                }
                Ok(answer.trim() == text)
            }
            Format::Number {
                value,
                tolerance,
                unit,
            } => {
                let numeric = unit
                    .as_deref()
                    .and_then(|u| text.strip_suffix(u))
                    .unwrap_or(text)
                    .trim();
                let number = numeric
                    .replace('−', "-")
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or("enter a finite number in the displayed units, e.g. 1.25 or 1.25e-3")?;
                // Compare exact numbers directly. Only relax the rounding
                // boundary of an explicitly authored nonzero tolerance.
                let rounding = if *tolerance > 0. {
                    f64::EPSILON * value.abs().max(number.abs()).max(*tolerance)
                } else {
                    0.
                };
                let delta = (number - value).abs();
                Ok(delta.is_finite() && (delta <= *tolerance || delta - tolerance <= rounding))
            }
            Format::Sequence { parts, separator } => {
                if text.starts_with('[') {
                    let pieces: Vec<String> =
                        serde_json::from_str(text).map_err(|_| "expected a JSON list of parts")?;
                    let mut expected: Vec<_> = parts.iter().collect();
                    let mut got: Vec<_> = pieces.iter().collect();
                    expected.sort();
                    got.sort();
                    if got != expected {
                        return Err("use every piece exactly once".into());
                    }
                    Ok(*parts == pieces)
                } else {
                    Ok(normalize(&parts.join(separator), true) == normalize(text, true))
                }
            }
            _ => Err("this activity needs a different action".into()),
        }
    }
}

fn shuffle(values: &[String], seed: &str) -> Vec<String> {
    let mut ordered: Vec<_> = values.iter().enumerate().collect();
    ordered.sort_by_cached_key(|(i, _)| digest::hash(format!("{seed}:{i}").as_bytes()));
    ordered.into_iter().map(|(_, s)| s.clone()).collect()
}

impl Course {
    pub fn read(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut course: Self =
            serde_json::from_slice(&data).map_err(|e| format!("{}: {e}", path.display()))?;
        course.validate()?;
        course.supply_probes()?;
        Ok(course)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.graph.goal.target.trim().is_empty() || self.graph.nodes.is_empty() {
            return Err("a course needs a target and at least one topic".into());
        }
        let mut nodes = BTreeSet::new();
        for node in &self.graph.nodes {
            if node.id.trim().is_empty() || node.title.trim().is_empty() || !nodes.insert(&node.id)
            {
                return Err(format!(
                    "every topic needs a title and a unique id, check {:?}",
                    node.id
                ));
            }
        }
        for edge in &self.graph.edges {
            if edge.from == edge.to || !nodes.contains(&edge.from) || !nodes.contains(&edge.to) {
                return Err(format!(
                    "invalid link {} → {}, run validate --preview",
                    edge.from, edge.to
                ));
            }
        }
        for edge in self
            .graph
            .edges
            .iter()
            .filter(|e| !e.needs_goals.is_empty())
        {
            let from = self.graph.node(&edge.from).expect("checked endpoint");
            if edge.needs_goals.iter().any(|&i| i >= from.goals.len()) {
                return Err(format!(
                    "{} → {}: needs_goals must use zero-based goal indices",
                    edge.from, edge.to
                ));
            }
        }
        if let Some(cycle) = self.graph.find_requires_cycle() {
            return Err(format!(
                "circular prerequisites {cycle:?}, inspect `validate --preview`"
            ));
        }
        let mut ids = BTreeSet::new();
        let mut codes = BTreeSet::new();
        let mut covered = BTreeSet::new();
        for item in &self.items {
            if !nodes.contains(&item.node) {
                return Err(format!("{}: unknown topic {}", item.id, item.node));
            }
            if !ids.insert(&item.id)
                || item.id.starts_with("@probe:")
                || item.id.starts_with("@bank:")
            {
                return Err(format!("duplicate or reserved item id: {}", item.id));
            }
            item.validate().map_err(|e| format!("{}: {e}", item.id))?;
            if !matches!(item.format, Format::Lesson { .. }) {
                covered.insert(&item.node);
            }
            if matches!(item.format, Format::Fluency { .. })
                && super::engine::diagnostic(self, item)
            {
                return Err(format!(
                    "{}: give this drill a separate topic from the code challenge",
                    item.id
                ));
            }
            if let Format::Code { exercise } = &item.format {
                if !codes.insert(item.key()) {
                    return Err(format!("duplicate exercise {exercise}"));
                }
                if let Some(id) = super::coding::builtin_node(exercise) {
                    if item.node != id {
                        return Err(format!("{exercise} belongs to topic {id}"));
                    }
                }
            }
        }
        for node in &self.graph.nodes {
            if !covered.contains(&node.id) && node.probe.trim().is_empty() {
                return Err(format!("{} needs a prompt or study material", node.id));
            }
            if !node.checkpoints.is_empty() {
                let unique: BTreeSet<_> = node.checkpoints.iter().collect();
                if node.checkpoints.len() != node.goals.len() || unique.len() != node.goals.len() {
                    return Err(format!(
                        "{} needs one distinct checkpoint per goal",
                        node.id
                    ));
                }
                for id in &node.checkpoints {
                    if !self.item(id).is_some_and(|i| {
                        i.node == node.id
                            && !matches!(i.format, Format::Lesson { .. } | Format::Code { .. })
                            && !super::engine::diagnostic(self, i)
                    }) {
                        return Err(format!(
                            "{}: checkpoint {id:?} must be a gradable study question on this topic",
                            node.id
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// A graph from an earlier version is already useful. Prefer a current
    /// banked task, then the node's own question with transparent self-marking.
    pub(super) fn supply_probes(&mut self) -> Result<(), String> {
        let covered: BTreeSet<_> = self
            .items
            .iter()
            .filter(|i| !matches!(i.format, Format::Lesson { .. }))
            .map(|i| i.node.clone())
            .collect();
        let mut bank_items = None;
        for node in self.graph.nodes.iter().filter(|n| !covered.contains(&n.id)) {
            let mut add = |id: String, format: Format| {
                self.items.push(Item {
                    id,
                    node: node.id.clone(),
                    prompt: node.probe.clone(),
                    seconds: None,
                    hint: None,
                    explanation: None,
                    source: None,
                    format,
                })
            };
            if node.gradable && matches!(node.kind, Kind::Skill | Kind::Tool) {
                if bank_items.is_none() {
                    bank_items = Some(super::coding::banked()?);
                }
                let items = bank_items.as_ref().expect("loaded exercise bank");
                let mut available = false;
                for (key, _) in items.iter().filter(|(_, m)| m.concept_id == node.id) {
                    add(
                        format!("@bank:{key}"),
                        Format::Code {
                            exercise: key.clone(),
                        },
                    );
                    available = true;
                }
                if available {
                    continue;
                }
            }
            let mut rubric: Vec<String> = node
                .goals
                .iter()
                .filter(|s| !s.trim().is_empty())
                .cloned()
                .collect();
            if rubric.is_empty() {
                rubric.push("Did you complete the whole task without looking anything up?".into());
            }
            add(
                format!("@probe:{}", node.id),
                Format::SelfCheck {
                    rubric,
                    sample: None,
                },
            );
        }
        Ok(())
    }

    pub(super) fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn from_pairs(title: &str, text: &str) -> Result<Self, String> {
        let mut items = Vec::new();
        let mut nodes = Vec::new();
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let (prompt, answer) = line
                .split_once('\t')
                .or_else(|| line.split_once("::"))
                .ok_or_else(|| {
                    format!(
                        "line {}: separate prompt and answer with :: or a tab",
                        i + 1
                    )
                })?;
            if prompt.trim().is_empty() || answer.trim().is_empty() {
                return Err(format!("line {} needs both a prompt and an answer", i + 1));
            }
            let id = format!("q{}", items.len() + 1);
            nodes.push(Node {
                id: id.clone(),
                title: prompt.trim().chars().take(60).collect(),
                kind: Kind::Fact,
                probe: prompt.trim().into(),
                goals: vec![],
                relevance: 1.,
                cost_minutes: 1,
                provenance: Provenance::User,
                gradable: false,
                checkpoints: vec![],
            });
            items.push(Item {
                id: id.clone(),
                node: id,
                prompt: prompt.trim().into(),
                seconds: None,
                hint: None,
                explanation: None,
                source: None,
                format: Format::Recall {
                    answers: vec![answer.trim().into()],
                    case_sensitive: false,
                },
            });
        }
        let course = Self {
            graph: Graph {
                goal: Goal {
                    id: "custom".into(),
                    target: title.trim().into(),
                    deadline: None,
                    budget_hours: 1,
                },
                nodes,
                edges: vec![],
                state: Default::default(),
            },
            items,
            archived: false,
            description: None,
        };
        course.validate()?;
        Ok(course)
    }

    pub fn create(mut self, name: &str) -> Result<std::path::PathBuf, String> {
        valid_name(name)?;
        self.validate()?;
        self.graph.goal.id = name.to_owned();
        let path = store::goals_dir()?.join(format!("{name}.json"));
        let _guard = store::lock(&path)?;
        if path.exists() || super::log_path(&path).exists() || store::fluency_path(&path).exists() {
            return Err(format!(
                "a goal or progress already exists for {name:?}, choose another name"
            ));
        }
        store::save_json(&path, &self)?;
        Ok(path)
    }
}

pub fn valid_name(name: &str) -> Result<(), String> {
    store::component(name)?;
    if name.ends_with(".json")
        || name.ends_with(".fluency")
        || name.ends_with(".session")
        || name.starts_with('.')
        || name.starts_with('-')
        || name.trim() != name
        || name.len() > 180
    {
        return Err("use a short goal name without a leading dot, dash or file extension".into());
    }
    Ok(())
}
