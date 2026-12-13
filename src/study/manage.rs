//! Authoring changes share practice's lock. Serialize only the changed
//! fields so unrelated metadata and the interview survive editing.
use super::{author::read_json, engine, Course, Format, Item};
use crate::{digest, store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Deserialize)]
pub(super) struct Request {
    revision: String,
    #[serde(flatten)]
    change: Change,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Change {
    Rename {
        title: String,
        description: Option<String>,
        deadline: Option<String>,
    },
    Archive {
        archived: bool,
    },
    Edit {
        item: Box<Item>,
    },
    ArchiveItem {
        id: String,
    },
    RestoreItem {
        id: String,
    },
    DeleteItem {
        id: String,
    },
    Delete {
        confirm: String,
    },
}

#[derive(Deserialize, Serialize)]
struct Stored {
    index: usize,
    item: Value,
    node: Option<(usize, Value)>,
}

fn shelves(raw: &Value) -> Result<Vec<Stored>, String> {
    raw.get("_shelf").map_or_else(
        || Ok(vec![]),
        |a| serde_json::from_value(a.clone()).map_err(|e| e.to_string()),
    )
}

fn revision(raw: &Value) -> String {
    digest::hash(&serde_json::to_vec(raw).expect("JSON value"))
}

pub(super) fn editor(path: &Path) -> Result<Value, String> {
    let _lock = store::lock(path)?;
    let raw = read_json(path)?;
    let mut course: Course = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
    course.graph.state = Default::default();
    let shelf = shelves(&raw)?
        .into_iter()
        .map(|s| json!({"id":s.item["id"],"prompt":s.item["prompt"]}))
        .collect::<Vec<_>>();
    Ok(
        json!({"revision":revision(&raw),"course":course,"shelf":shelf,
        "archived":course.archived,"active":engine::log(path)?.active.and_then(|s|s.turn).map(|t|t.id)}),
    )
}

fn list<'a>(raw: &'a mut Value, key: &str) -> Result<&'a mut Vec<Value>, String> {
    raw[key]
        .as_array_mut()
        .ok_or_else(|| format!("expected a list of {key}"))
}

fn position(data: &[Value], id: &str) -> Result<usize, String> {
    data.iter()
        .position(|v| v["id"] == id)
        .ok_or("unknown activity or topic".into())
}

/// Removing the only question on a free-standing topic must also remove
/// its fallback probe. Never drop an edge or silently remove sibling items.
fn take(raw: &mut Value, id: &str) -> Result<Stored, String> {
    let items = list(raw, "items")?;
    let index = position(items, id)?;
    let item = items.remove(index);
    let node_id = item["node"].as_str().ok_or("missing topic")?;
    let mut siblings = items.iter().filter(|i| i["node"] == node_id).peekable();
    let node = if siblings.peek().is_none() && item["kind"] != "lesson" {
        if list(raw, "edges")?
            .iter()
            .any(|e| e["from"] == node_id || e["to"] == node_id)
        {
            return Err(
                "This topic has links. Add a replacement question before removing its last check."
                    .into(),
            );
        }
        let nodes = list(raw, "nodes")?;
        if nodes.len() == 1 {
            return Err(
                "A set needs at least one question. Archive or delete the whole set instead."
                    .into(),
            );
        }
        let at = position(nodes, node_id)?;
        Some((at, nodes.remove(at)))
    } else {
        if item["kind"] != "lesson" && siblings.all(|i| i["kind"] == "lesson") {
            return Err(
                "Archive the linked lesson first or add another question to this topic.".into(),
            );
        }
        None
    };
    Ok(Stored { index, item, node })
}

fn edit(raw: &mut Value, item: &Item) -> Result<(), String> {
    let items = list(raw, "items")?;
    let at = position(items, &item.id)?;
    let old: Item = serde_json::from_value(items[at].clone()).map_err(|e| e.to_string())?;
    if matches!((&old.format, &item.format), (Format::Fluency {target_ms:a,..}, Format::Fluency {target_ms:b,..}) if a != b)
    {
        return Err("Use a new drill for a different time target.".into());
    }
    if old.node != item.node
        || old.kind() != item.kind()
        || (matches!(old.format, Format::Code { .. }) && old.key() != item.key())
    {
        return Err("Use a new activity for a different topic, type or exercise.".into());
    }
    // Preserve fields added outside the editor. Remove optional fields
    // omitted from the replacement, so clearing a hint actually clears it.
    let published = json!(old);
    let target = items[at].as_object_mut().ok_or("invalid activity")?;
    target.retain(|k, _| published.get(k).is_none());
    target.extend(json!(item).as_object().expect("item object").clone());
    // Keep automatically generated topic names and probes in sync. A
    // separate, explicitly authored probe must survive a wording fix.
    let nodes = list(raw, "nodes")?;
    let index = position(nodes, &item.node)?;
    let node = &mut nodes[index];
    if node["probe"] == old.prompt {
        node["probe"] = json!(item.prompt);
        for size in [60, 70] {
            if node["title"] == old.prompt.chars().take(size).collect::<String>() {
                node["title"] = json!(item.prompt.chars().take(size).collect::<String>());
                break;
            }
        }
    }
    Ok(())
}

pub(super) fn apply(path: &Path, req: Request, stored_name: Option<&str>) -> Result<Value, String> {
    let _lock = store::lock(path)?;
    let mut raw = read_json(path)?;
    if req.revision != revision(&raw) {
        return Err(
            "This set changed in another tab or terminal. Reopen the editor and try again.".into(),
        );
    }
    let mut shelf = shelves(&raw)?;
    match req.change {
        Change::Rename {
            title,
            description,
            deadline,
        } => {
            let title = title.trim();
            if title.is_empty() || title.chars().count() > 200 {
                return Err("Choose a title of 1–200 characters.".into());
            }
            if deadline
                .as_ref()
                .is_some_and(|d| !d.is_empty() && crate::record::day_number(d).is_none())
            {
                return Err("Choose a valid calendar date.".into());
            }
            raw["goal"]["target"] = json!(title);
            raw["goal"]["deadline"] = json!(deadline.filter(|d| !d.is_empty()));
            raw["description"] = json!(description.filter(|s| !s.trim().is_empty()));
        }
        Change::Archive { archived } => {
            raw["_archived"] = json!(archived);
        }
        Change::Edit { item } => edit(&mut raw, &item)?,
        Change::ArchiveItem { id } => shelf.push(take(&mut raw, &id)?),
        Change::RestoreItem { id } => {
            let index = shelf
                .iter()
                .position(|s| s.item["id"] == id)
                .ok_or("unknown archived activity")?;
            let saved = shelf.remove(index);
            let node = saved.node.or_else(|| {
                shelf
                    .iter_mut()
                    .find(|s| s.item["node"] == saved.item["node"] && s.node.is_some())
                    .and_then(|s| s.node.take())
            });
            if let Some((pos, node)) = node {
                if saved.item["kind"] == "lesson" {
                    return Err("Restore a question on this topic before its lesson.".into());
                }
                let nodes = list(&mut raw, "nodes")?;
                nodes.insert(pos.min(nodes.len()), node);
            }
            let items = list(&mut raw, "items")?;
            items.insert(saved.index.min(items.len()), saved.item);
        }
        Change::DeleteItem { id } => {
            let removed = if let Some(index) = shelf.iter().position(|e| e.item["id"] == id) {
                shelf.remove(index)
            } else {
                take(&mut raw, &id)?
            };
            // Keep the topic available for any archived siblings.
            if let Some(node) = removed.node {
                let mut remaining = shelf
                    .iter_mut()
                    .filter(|s| s.item["node"] == removed.item["node"])
                    .peekable();
                if remaining.peek().is_some() {
                    let other = remaining.find(|s| s.item["kind"] != "lesson").ok_or(
                        "Delete the archived lesson first, or keep a question on this topic.",
                    )?;
                    other.node = Some(node);
                }
            }
        }
        Change::Delete { confirm } => {
            let name = stored_name.ok_or("Only sets in the local library can be deleted here.")?;
            if raw["goal"]["target"] != confirm {
                return Err("Enter the full set name to confirm.".into());
            }
            if engine::log(path)?.active.is_some_and(|s| s.ended.is_none()) {
                return Err("Finish your session before deleting this set.".into());
            }
            return super::trash::remove(path, name, &confirm);
        }
    }
    raw["_shelf"] = json!(shelf);
    let mut course: Course = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
    course.validate()?;
    course.supply_probes()?;
    engine::check_active(path, &course)
        .map_err(|_| "Finish the current prompt before changing it.")?;
    store::save_json(path, &raw)?;
    Ok(json!({"revision":revision(&raw)}))
}

pub(super) fn check_reserved(raw: &Value, course: &Course) -> Result<(), String> {
    for s in shelves(raw)? {
        if course.items.iter().any(|i| s.item["id"] == i.id)
            || s.node
                .as_ref()
                .is_some_and(|(_, node)| course.graph.nodes.iter().any(|n| node["id"] == n.id))
        {
            return Err("An archived activity or topic already uses this id. Restore it or choose another id.".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::study::{act, Action, Addition, Request as Study, Runner};

    fn change(path: &Path, info: &Value, mut data: Value) -> Result<Value, String> {
        data["revision"] = info["revision"].clone();
        apply(path, serde_json::from_value(data).unwrap(), None)
    }

    #[test]
    fn stale_or_active_edits_never_replace_learner_work() {
        let dir = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &dir.path().join("course.json");
        let mut raw = json!(Course::from_pairs("study", "A :: 1\nB :: 2").unwrap());
        raw["private"] = json!("local");
        raw["items"][0]["custom"] = json!("mine");
        store::save_json(path, &raw).unwrap();
        let info = editor(path).unwrap();
        assert!(!info.to_string().contains("local"));
        let mut item = info["course"]["items"][0].clone();
        item["prompt"] = json!("Edited");
        let edit = json!({"action":"edit","item":item});
        change(path, &info, edit.clone()).unwrap();
        assert!(change(path, &info, edit.clone())
            .unwrap_err()
            .contains("changed"));
        let new = editor(path).unwrap();
        let before = std::fs::read(path).unwrap();
        let saved = read_json(path).unwrap();
        assert_eq!(saved["items"][0]["custom"], "mine");
        assert_eq!(saved["private"], "local");
        let runner = Runner::default();
        act(path, Study::new(Action::Open), &runner).unwrap();
        let mut save = Study::new(Action::Save);
        save.edits.draft = Some("draft".into());
        act(path, save, &runner).unwrap();
        let mut changed = edit;
        changed["item"]["answers"] = json!(["new"]);
        assert!(change(path, &new, changed)
            .unwrap_err()
            .contains("current prompt"));
        for action in ["archive_item", "delete_item"] {
            assert!(change(path, &new, json!({"action":action,"id":"q1"})).is_err());
        }
        assert!(change(path, &new, json!({"action":"delete","confirm":"study"})).is_err());
        assert_eq!(std::fs::read(path).unwrap(), before);
        assert_eq!(
            act(path, Study::new(Action::Open), &runner).unwrap()["draft"],
            "draft"
        );
    }

    #[test]
    fn removing_an_isolated_topic_is_reversible_and_never_resurrects_a_probe() {
        let dir = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let path = &dir.path().join("course.json");
        let mut course = Course::from_pairs("study", "A :: 1\nB :: 2").unwrap();
        let mut extra = course.items[0].clone();
        extra.id = "variant".into();
        course.items.push(extra.clone());
        store::save_json(path, &course).unwrap();
        let run = |action: &str, id: &str| {
            change(
                path,
                &editor(path).unwrap(),
                json!({"action":action,"id":id}),
            )
            .unwrap()
        };
        run("archive_item", "variant");
        run("archive_item", "q1");
        let after = Course::read(path).unwrap();
        assert_eq!(after.items.len(), 1);
        assert_eq!(after.graph.nodes.len(), 1);
        assert!(!serde_json::to_string(&super::super::export(path).unwrap())
            .unwrap()
            .contains("variant"));
        run("restore_item", "variant");
        assert_eq!(Course::read(path).unwrap().items.len(), 2);
        run("archive_item", "variant");
        run("delete_item", "variant");
        run("restore_item", "q1");
        assert_eq!(Course::read(path).unwrap().items.len(), 2);
        run("archive_item", "q1");
        let addition = Addition::parse(
            &json!({"items":[course.items[0]],"nodes":[course.graph.nodes[0]]}).to_string(),
        )
        .unwrap();
        assert!(addition
            .append(path, false)
            .unwrap_err()
            .contains("archived"));
    }
}
