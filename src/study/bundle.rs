//! Portable course material. A package carries authored bytes only. The
//! recipient chooses a local runner and verifies every exercise from scratch.
use super::{coding, Course, Format, Runner};
use crate::{bank, digest, exercise, gate, store};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
enum Version {
    #[serde(rename = "benkyou-bundle-v1")]
    V1,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    format: Version,
    pub course: Course,
    exercises: Vec<Exercise>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Exercise {
    digest: String,
    files: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Entry {
    Directory {
        path: String,
    },
    Text {
        path: String,
        executable: bool,
        text: String,
    },
    Binary {
        path: String,
        executable: bool,
        hex: String,
    },
}

impl Entry {
    fn new(path: &str, mode: u8, bytes: &[u8]) -> Self {
        let path = path.to_string();
        let executable = mode == digest::EXEC;
        if mode == digest::DIR {
            Self::Directory { path }
        } else if let Ok(text) = std::str::from_utf8(bytes) {
            Self::Text {
                path,
                executable,
                text: text.into(),
            }
        } else {
            Self::Binary {
                path,
                executable,
                hex: digest::hex(bytes),
            }
        }
    }

    fn path(&self) -> &str {
        match self {
            Self::Directory { path } | Self::Text { path, .. } | Self::Binary { path, .. } => path,
        }
    }

    fn validate(&self) -> Result<(), String> {
        let path = self.path();
        if digest::FILES.contains(&path) && !matches!(self, Self::Directory { .. }) {
            return Ok(());
        }
        let mut components = path.split('/');
        let root = components.next().unwrap_or_default();
        if !digest::DIRS.contains(&root)
            || components.clone().count() == 0
            || components.clone().count() > 64
        {
            return Err(format!("unexpected exercise path {path:?}"));
        }
        components.try_for_each(store::component)
    }

    fn write(&self, root: &Path) -> Result<(), String> {
        let path = gate::safe_join(root, self.path())?;
        let parent = path.parent().ok_or("missing parent directory")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let (bytes, executable) = match self {
            Self::Directory { .. } => return fs::create_dir_all(path).map_err(|e| e.to_string()),
            Self::Text {
                text, executable, ..
            } => (text.as_bytes().to_vec(), executable),
            Self::Binary {
                hex, executable, ..
            } => {
                if !hex.len().is_multiple_of(2) || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return Err(format!("invalid binary encoding in {}", self.path()));
                }
                let bytes = (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("checked byte"))
                    .collect();
                (bytes, executable)
            }
        };
        fs::write(&path, bytes).map_err(|e| e.to_string())?;
        fs::set_permissions(
            path,
            fs::Permissions::from_mode(if *executable { 0o755 } else { 0o644 }),
        )
        .map_err(|e| e.to_string())
    }
}

impl Exercise {
    fn export(name: &str, node: &str) -> Result<Self, String> {
        let expected = coding::key(name);
        let mut files = vec![];
        let mut hash = digest::Sha256::new();
        let mut capture = |path: &str, mode: u8, bytes: &[u8]| {
            digest::feed(&mut hash, path, mode, bytes);
            files.push(Entry::new(path, mode, bytes));
        };
        if let Some(builtin) = coding::builtin(name) {
            for &(path, text) in builtin {
                capture(path, digest::FILE, text.as_bytes());
            }
        } else {
            let dir = bank::item_dir(&bank::bank_dir()?, &expected)?;
            if dir.is_symlink()
                || !bank::newest_attestation(&dir)
                    .is_some_and(|g| g.holds() && g.digest == expected)
            {
                return Err(format!("{expected}: no accepted local exercise to export"));
            }
            digest::visit_exercise(&dir, &mut capture)?;
            if exercise::load(&dir)?.task.concept_id != node {
                return Err(format!("{expected}: expected exercise for {node}"));
            }
        }
        if digest::hex(&hash.finish()) != expected {
            return Err(format!("{expected}: exercise changed since it was gated"));
        }
        for file in &files {
            file.validate()?;
        }
        Ok(Self {
            digest: expected,
            files,
        })
    }

    fn stage(&self, dir: &Path, node: &str) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        for entry in &self.files {
            entry.validate()?;
            if !seen.insert(entry.path()) {
                return Err(format!("duplicate exercise path {:?}", entry.path()));
            }
            entry.write(dir)?;
        }
        if digest::exercise_digest(dir)? != self.digest {
            return Err(format!("{}: exercise digest mismatch", self.digest));
        }
        let task = exercise::load(dir)?;
        if task.task.concept_id != node {
            return Err(format!("{}: expected exercise for {node}", self.digest));
        }
        if task.limits.setup_secs > 900
            || task.limits.learner_secs > 900
            || task.limits.check_secs > 900
            || task.known_bad.len() > 64
        {
            return Err(
                "portable exercises allow at most 900 seconds per step and 64 negative tests"
                    .into(),
            );
        }
        Ok(())
    }
}

impl Bundle {
    pub fn export(path: &Path) -> Result<Self, String> {
        let mut course = super::export(path)?;
        let mut exercises = Vec::new();
        for item in &mut course.items {
            if let Format::Code { exercise } = &mut item.format {
                let source = Exercise::export(exercise, &item.node)?;
                // Starter ids may mean different bytes on different versions.
                *exercise = source.digest.clone();
                exercises.push(source);
            }
        }
        Ok(Self {
            format: Version::V1,
            course,
            exercises,
        })
    }

    pub fn install(mut self, name: &str, runner: &Runner) -> Result<PathBuf, String> {
        self.course.graph.state = Default::default();
        self.course
            .create_checked(name, |course| verify(course, self.exercises, runner))
    }
}

fn verify(course: &Course, exercises: Vec<Exercise>, runner: &Runner) -> Result<(), String> {
    let mut targets: BTreeMap<_, _> = course
        .items
        .iter()
        .filter_map(|i| match &i.format {
            Format::Code { exercise } => Some((exercise.as_str(), i.node.as_str())),
            _ => None,
        })
        .collect();
    if targets.len() != exercises.len() || targets.keys().any(|k| k.len() != 64) {
        return Err(
            "a bundle needs exactly one source for each code exercise, referenced by digest".into(),
        );
    }
    if exercises.is_empty() {
        return Ok(());
    }
    let scratch = store::Scratch::new(&std::env::temp_dir())?;
    let mut sources = Vec::new();
    // Fully validate all names, references and bytes before starting any job.
    for (index, exercise) in exercises.into_iter().enumerate() {
        let node = targets
            .remove(exercise.digest.as_str())
            .ok_or("unexpected or duplicate exercise digest")?;
        let dir = scratch.path().join(format!("exercise-{index}"));
        exercise.stage(&dir, node)?;
        sources.push((dir, exercise.digest));
    }
    let backend = runner.backend()?;
    let mut checked = Vec::new();
    for (dir, digest) in sources {
        let report = gate::run_gate(&dir, scratch.path(), &store::now_iso(), backend)?;
        if report.attestation.digest != digest {
            return Err(format!("exercise {digest} changed while validating"));
        }
        if !report.attestation.holds() {
            // A failed recheck revokes an existing copy. It cannot introduce
            // a new exercise into the bank.
            report.persist(&dir)?;
            return Err(format!(
                "exercise {digest} failed local validation: {:?}",
                report.attestation.rejection
            ));
        }
        checked.push((dir, report));
    }
    for (dir, report) in checked {
        let result = report.persist(&dir)?;
        if let Some(error) = result["bank_failed"].as_str() {
            return Err(error.into());
        }
        let digest = &report.attestation.digest;
        let banked = bank::item_dir(&bank::bank_dir()?, digest)?;
        if exercise::require_current(&banked, backend)? != *digest {
            return Err("stored exercise does not match locally validated source".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_directories_binary_files_and_execute_permissions_round_trip() {
        let tmp = store::Scratch::new(&std::env::temp_dir()).unwrap();
        let entries = [
            Entry::new("setup/empty", digest::DIR, &[]),
            Entry::new("setup/data.raw", digest::FILE, &[0, 255, 128]),
            Entry::new("check/test.sh", digest::EXEC, b"exit 0\n"),
        ];
        let wire = serde_json::to_vec(&entries).unwrap();
        let decoded: Vec<Entry> = serde_json::from_slice(&wire).unwrap();
        for e in decoded {
            e.validate().unwrap();
            e.write(tmp.path()).unwrap();
        }
        assert!(tmp.path().join("setup/empty").is_dir());
        assert_eq!(
            fs::read(tmp.path().join("setup/data.raw")).unwrap(),
            [0, 255, 128]
        );
        assert_ne!(
            fs::metadata(tmp.path().join("check/test.sh"))
                .unwrap()
                .permissions()
                .mode()
                & 0o111,
            0
        );
        assert!(Entry::Binary {
            path: "setup/invalid".into(),
            executable: false,
            hex: "☝".into()
        }
        .write(tmp.path())
        .is_err());
    }
}
