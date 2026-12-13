//! A recoverable local deletion. Snapshot all three documents before
//! unlinking any of them. Never touch banked files or workspace trees.
use super::{log_path, valid_name};
use crate::store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
struct Backup {
    name: String,
    title: String,
    material: String,
    practice: Option<String>,
    session: Option<String>,
}

fn dir() -> Result<PathBuf, String> {
    let dir = store::data_dir()?.join("trash");
    if dir.is_symlink() {
        return Err("expected a private trash directory".into());
    }
    Ok(dir)
}

fn snapshot(path: &Path) -> Result<Option<String>, String> {
    if path.is_symlink() {
        return Err("cannot move linked data files".into());
    }
    match fs::read_to_string(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

// Called only while holding the original goal lock.
pub(super) fn remove(path: &Path, name: &str, title: &str) -> Result<Value, String> {
    valid_name(name)?;
    if store::goal_path(name)? != path {
        return Err("expected a stored goal".into());
    }
    let practice = store::fluency_path(path);
    let session = log_path(path);
    let backup = Backup {
        name: name.into(),
        title: title.into(),
        material: snapshot(path)?.ok_or("missing goal")?,
        practice: snapshot(&practice)?,
        session: snapshot(&session)?,
    };
    let id = store::nonce()?;
    let folder = dir()?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    store::save_json(&folder.join(format!("{id}.json")), &backup)?;
    for file in [path, &practice, &session] {
        if let Err(e) = fs::remove_file(file) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(format!(
                    "Backup saved in Trash. Could not remove {}: {e}",
                    file.display()
                ));
            }
        }
    }
    Ok(json!({"deleted":id}))
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn has_backups() -> bool {
    dir()
        .ok()
        .and_then(|p| fs::read_dir(p).ok())
        .is_some_and(|entries| {
            entries.flatten().any(|e| {
                let path = e.path();
                path.extension().is_some_and(|e| e == "json")
                    && path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(valid_id)
            })
        })
}

pub(super) fn list() -> Result<Vec<Value>, String> {
    let mut rows = vec![];
    let dir = dir()?;
    if !dir.exists() {
        return Ok(rows);
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        let Some(id) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| valid_id(s))
        else {
            continue;
        };
        if !path.is_file() || path.is_symlink() || path.extension().is_none_or(|ext| ext != "json")
        {
            continue;
        }
        if let Ok(backup) = read(&path) {
            rows.push(json!({"id":id,"name":backup.name,"title":backup.title}));
        }
    }
    rows.sort_by(|a, b| a["title"].as_str().cmp(&b["title"].as_str()));
    Ok(rows)
}

fn read(file: &Path) -> Result<Backup, String> {
    let text = snapshot(file)?.ok_or("unknown deleted set")?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub(super) fn restore(id: &str) -> Result<Value, String> {
    if !valid_id(id) {
        return Err("invalid restore id".into());
    }
    let file = dir()?.join(format!("{id}.json"));
    let _lock = store::lock(&file)?;
    let backup = read(&file)?;
    valid_name(&backup.name)?;
    let mut name = backup.name;
    let paths = |path: &Path| {
        [
            path.to_path_buf(),
            store::fluency_path(path),
            log_path(path),
        ]
    };
    let exists = |path: &Path| paths(path).iter().any(|p| p.exists() || p.is_symlink());
    let folder = store::goals_dir()?;
    let mut path = folder.join(format!("{name}.json"));
    let mut material = backup.material;
    if exists(&path) {
        name = format!("restored-{}", &id[..12]);
        path = folder.join(format!("{name}.json"));
        let mut raw: Value = serde_json::from_str(&material).map_err(|e| e.to_string())?;
        raw["goal"]["id"] = json!(name);
        material = serde_json::to_string_pretty(&raw).map_err(|e| e.to_string())?;
    }
    let _goal = store::lock(&path)?;
    if exists(&path) {
        return Err("The restore destination is already in use.".into());
    }
    if let Some(data) = backup.practice {
        store::write_atomic(&store::fluency_path(&path), &data)?;
    }
    if let Some(data) = backup.session {
        store::write_atomic(&log_path(&path), &data)?;
    }
    // Publish last. A failed restore keeps its backup.
    store::write_atomic(&path, &material)?;
    fs::remove_file(file)
        .map_err(|e| format!("Restored {name}, but could not remove the backup: {e}"))?;
    Ok(json!({"key":format!("goal/{name}"),"name":name}))
}
