//! Explicit AnkiConnect transfers for authored recall items. A pull stores a
//! private queue snapshot. It can never add an attempt or pass a prerequisite.
use super::{engine, log_path, Course, Format, Item};
use crate::anki::{self, AnkiConnect, Note};
use crate::{digest, store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardSync {
    Preview,
    Push,
    Pull,
    UseAnki,
    Local,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    New,
    Due,
    Scheduled,
    Inactive,
    Changed,
    Missing,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct CardState {
    fingerprint: String,
    status: Status,
    reviews: u64,
    lapses: u64,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Snapshot {
    goal: String,
    deck: String,
    day: i64,
    use_anki: bool,
    items: BTreeMap<String, CardState>,
}

impl Snapshot {
    pub(super) fn owns(&self, goal: &str, item: &Item) -> bool {
        self.use_anki
            && self.goal == goal
            && self.items.get(&item.id).is_some_and(|state| {
                matches!(state.status, Status::Due | Status::New | Status::Scheduled)
                    && state.fingerprint == item.fingerprint()
            })
    }

    pub(super) fn summary(&self, course: &Course) -> Value {
        let mut counts = BTreeMap::new();
        for item in &course.items {
            if !matches!(item.format, Format::Recall { .. }) {
                continue;
            }
            let status = match self.items.get(&item.id) {
                None => Status::Missing,
                Some(state)
                    if self.goal != course.graph.goal.id
                        || state.fingerprint != item.fingerprint() =>
                {
                    Status::Changed
                }
                Some(state) => state.status,
            };
            *counts.entry(status).or_insert(0usize) += 1;
        }
        json!({"deck":self.deck,"day":self.day,"use_anki":self.use_anki && self.goal==course.graph.goal.id,"counts":counts})
    }
}

fn field(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

struct Projection {
    deck: String,
    prefix: String,
    notes: BTreeMap<String, Note>,
}

impl Projection {
    fn new(course: &Course, deck: String) -> Result<Self, String> {
        anki::validate_cards(&[], &deck)?;
        let namespace = serde_json::to_vec(&(&deck, &course.graph.goal.id)).expect("strings");
        let prefix = format!("benkyou:study:{}:", digest::hash(&namespace));
        let mut notes = BTreeMap::new();
        for item in &course.items {
            let Format::Recall { answers, .. } = &item.format else {
                continue;
            };
            let guid = format!("{prefix}{}", digest::hash(item.id.as_bytes()));
            notes.insert(
                item.id.clone(),
                Note {
                    deck_name: deck.clone(),
                    model_name: anki::MODEL_BASIC.to_owned(),
                    fields: BTreeMap::from([
                        ("BenkyouGuid".into(), guid),
                        ("Concept".into(), field(&course.graph.goal.target)),
                        ("Front".into(), field(&item.prompt)),
                        (
                            "Back".into(),
                            answers
                                .iter()
                                .map(|s| field(s))
                                .collect::<Vec<_>>()
                                .join("<br>"),
                        ),
                        (
                            "Example".into(),
                            item.explanation.as_deref().map(field).unwrap_or_default(),
                        ),
                    ]),
                    tags: vec!["benkyou::study".into()],
                },
            );
        }
        if notes.is_empty() {
            return Err("this course has no recall questions to send to Anki".into());
        }
        Ok(Self {
            deck,
            prefix,
            notes,
        })
    }

    fn find(&self, client: &AnkiConnect, condition: &str) -> Result<BTreeSet<u64>, String> {
        let deck = anki::search_literal(&self.deck);
        let query = format!(
            r#""deck:{deck}" -"deck:{deck}::*" "BenkyouGuid:{}*"{condition}"#,
            self.prefix
        );
        let response = client.call("findCards", json!({"query":query}))?;
        serde_json::from_value(response).map_err(|e| format!("invalid findCards result: {e}"))
    }

    fn pull(
        &self,
        client: &AnkiConnect,
        course: &Course,
        use_anki: bool,
    ) -> Result<Snapshot, String> {
        // Query Anki's own scheduling search. The numeric due field can
        // represent a timestamp, a collection day or a new-card position.
        let ids: Vec<_> = self.find(client, "")?.into_iter().collect();
        let due = self.find(client, " is:due")?;
        let new = self.find(client, " is:new")?;
        let inactive = self.find(client, " (is:suspended or is:buried)")?;
        let by_guid: BTreeMap<_, _> = self
            .notes
            .iter()
            .map(|(id, n)| (n.fields["BenkyouGuid"].as_str(), (id, n)))
            .collect();
        let mut items: BTreeMap<_, _> = course
            .items
            .iter()
            .filter(|i| self.notes.contains_key(&i.id))
            .map(|i| {
                (
                    i.id.clone(),
                    CardState {
                        fingerprint: i.fingerprint(),
                        status: Status::Missing,
                        reviews: 0,
                        lapses: 0,
                    },
                )
            })
            .collect();
        for batch in ids.chunks(50) {
            let response = client.call("cardsInfo", json!({"cards":batch}))?;
            let details = response
                .as_array()
                .filter(|a| a.len() == batch.len())
                .ok_or("incomplete cardsInfo result")?;
            for (&id, card) in batch.iter().zip(details) {
                if card["cardId"] != id
                    || card["deckName"] != self.deck
                    || card["modelName"] != anki::MODEL_BASIC
                {
                    return Err("Anki card identity, deck or note type changed. Check the deck and pull again".into());
                }
                let fields = &card["fields"];
                let guid = fields["BenkyouGuid"]["value"]
                    .as_str()
                    .ok_or("missing BenkyouGuid")?;
                let Some(&(item, note)) = by_guid.get(guid) else {
                    continue;
                }; // archived or removed locally
                let entry = items.get_mut(item).expect("projected item");
                if entry.status != Status::Missing {
                    return Err(format!(
                        "multiple Anki cards match {item:?}. Resolve the duplicate before syncing"
                    ));
                }
                entry.status = if note.fields.iter().any(|(k, v)| fields[k]["value"] != *v) {
                    Status::Changed
                } else if inactive.contains(&id) {
                    Status::Inactive
                } else if new.contains(&id) {
                    Status::New
                } else if due.contains(&id) {
                    Status::Due
                } else {
                    Status::Scheduled
                };
                entry.reviews = card["reps"].as_u64().ok_or("missing Anki review count")?;
                entry.lapses = card["lapses"].as_u64().ok_or("missing Anki lapse count")?;
            }
        }
        Ok(Snapshot {
            goal: course.graph.goal.id.clone(),
            deck: self.deck.clone(),
            day: store::today(),
            use_anki,
            items,
        })
    }
}

/// The CLI is the only caller. Opening the study room never contacts Anki.
pub fn anki(
    path: &Path,
    mode: CardSync,
    deck: Option<String>,
    addr: &str,
) -> Result<Value, String> {
    if mode == CardSync::Local {
        let _lock = store::lock(path)?;
        super::export(path)?;
        let mut log = engine::log(path)?;
        if log.notebook.anki.take().is_some() {
            store::save_json(&log_path(path), &log)?;
        }
        return Ok(json!({"use_anki":false,"local":true}));
    }
    let course = super::export(path)?;
    let old = engine::log(path)?.notebook.anki;
    let previous = old.as_ref().filter(|s| s.goal == course.graph.goal.id);
    let deck = deck
        .or_else(|| previous.map(|s| s.deck.clone()))
        .unwrap_or_else(|| format!("Benkyou::{}", course.graph.goal.id));
    let projection = Projection::new(&course, deck.clone())?;
    let client = AnkiConnect::new(addr)?;
    if mode == CardSync::Preview {
        return Ok(
            json!({"dry_run":true,"deck":deck,"notes":projection.notes,"snapshot":previous.map(|s|s.summary(&course))}),
        );
    }
    let version = client.version()?;
    if version < 6 {
        return Err("expected AnkiConnect API version 6 or later".into());
    }
    if mode == CardSync::Push {
        let models = client.ensure_models()?;
        let report = client.push_notes(&deck, projection.notes.into_values().map(|n| (n, None)))?;
        return Ok(
            json!({"deck":deck,"anki_addr":client.addr,"models_created":models,
            "added":report.added,"updated":report.updated,"failed":report.failed}),
        );
    }
    let use_anki =
        mode == CardSync::UseAnki || previous.is_some_and(|s| s.deck == deck && s.use_anki);
    let snapshot = projection.pull(&client, &course, use_anki)?;
    let _lock = store::lock(path)?;
    let mut log = engine::log(path)?;
    let current = super::export(path)?;
    if old != log.notebook.anki
        || current.graph.goal.id != course.graph.goal.id
        || Projection::new(&current, deck)?.notes != projection.notes
    {
        return Err(
            "the study set or Anki settings changed during the pull. Try the pull again".into(),
        );
    }
    let result = json!({"summary":snapshot.summary(&course),"items":snapshot.items});
    log.notebook.anki = Some(snapshot);
    store::save_json(&log_path(path), &log)?;
    Ok(result)
}
