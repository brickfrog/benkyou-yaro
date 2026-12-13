//! Code is optional. Nothing probes a runtime until a code prompt is opened.
//! Embedded tasks earn their gate locally, just like imported tasks.
use super::material::{Format, Item};
use crate::exercise::{self, Reward};
use crate::gate::{self, WORK};
use crate::run::{Access, Backend, Job, Want};
use crate::{attempt, bank, browser, deps, digest, store};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

type Bundle = &'static [(&'static str, &'static str)];

macro_rules! bundle {
    ($name:expr, $($file:literal),+) => {
        &[$(($file, include_str!(concat!("../../assets/study/", $name, "/", $file)))),+]
    };
}
macro_rules! python {
    ($name:literal) => {
        bundle!(
            concat!("algorithms/", $name),
            "task.toml",
            "instruction.md",
            "setup/solution.py",
            "check/cases.py",
            "solution/solve.sh"
        )
    };
}

macro_rules! workshop {
    ($kind:literal, $($file:literal),+) => {
        bundle!(concat!("workshop/", $kind), "task.toml", "instruction.md", $($file),+, "check/cases.py","solution/solve.sh")
    };
}

// Files must follow the digest order. Each embedded task is also gated
// against the computed identity when materialized for the first time.
fn included(name: &str) -> Option<(&'static str, &'static str, Bundle)> {
    Some(match name {
        "builtin:pair" => ("find_pair", "Python", python!("pair")),
        "builtin:gap" => ("longest_gap", "Python", python!("gap")),
        "builtin:sql" => (
            "branch_counts",
            "SQLite",
            workshop!("sql", "setup/answer.sql", "setup/preview.py"),
        ),
        "builtin:debug" => (
            "renewals",
            "Debug Python",
            workshop!("debug", "setup/renew.py", "setup/test_renew.py"),
        ),
        "builtin:terminal" => (
            "late_titles",
            "Shell",
            workshop!("terminal", "setup/report.sh", "setup/sample.tsv"),
        ),
        "builtin:artifact" => (
            "loan_policy",
            "JSON",
            workshop!("artifact", "setup/policy.json"),
        ),
        _ => return None,
    })
}

pub(super) fn builtin(name: &str) -> Option<Bundle> {
    included(name).map(|(_, _, files)| files)
}

pub(super) fn builtin_node(name: &str) -> Option<&'static str> {
    included(name).map(|(node, _, _)| node)
}

pub(super) fn valid_key(name: &str) -> bool {
    builtin(name).is_some()
        || (name.len() == 64
            && name
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()))
}

/// Show the same bank entries to course authors and to older graphs. This
/// listing never probes a runner. Opening the task still verifies its
/// current bytes, runner and concept before it can be practiced.
pub(super) fn banked() -> Result<BTreeMap<String, bank::Meta>, String> {
    let root = bank::bank_dir()?;
    let mut items = bank::list(&root)?;
    items.retain(|key, meta| {
        key.len() == 64
            && meta.digest == *key
            && bank::newest_attestation(&root.join(key)).is_some_and(|g| {
                g.holds()
                    && g.digest == *key
                    && g.runner.semantics == crate::run::RUNNER_SEMANTICS
                    && matches!(g.runner.backend.as_str(), "sandbox" | "container")
            })
    });
    Ok(items)
}

pub(super) fn catalog() -> Result<Value, String> {
    let mut choices = Vec::new();
    let mut local = banked()?;
    for course in ["algorithms", "workshop"] {
        for item in super::sample(course)?.items {
            if let Format::Code { exercise } = &item.format {
                let (_, kind, _) =
                    included(exercise).ok_or("unexpected external exercise in starter")?;
                local.remove(&item.key());
                choices.push(
                    json!({"exercise":exercise, "node":item.node, "title":item.prompt,
                "kind":kind, "builtin":true}),
                );
            }
        }
    }
    for (digest, meta) in local {
        choices.push(
            json!({"exercise":digest, "node":meta.concept_id, "title":meta.slug,
            "kind":meta.kind, "builtin":false}),
        );
    }
    Ok(Value::Array(choices))
}

/// Compute the same identity as a gate without extracting a bundle when
/// rendering the library. The files above are in digest::FILES/DIRS order.
pub(super) fn key(name: &str) -> String {
    let Some(files) = builtin(name) else {
        return name.to_owned();
    };
    let mut hash = digest::Sha256::new();
    for (file, text) in files {
        digest::feed(&mut hash, file, 0, text.as_bytes());
    }
    digest::hex(&hash.finish())
}

#[derive(Default)]
pub struct Runner {
    pub container: bool,
    pub image: Option<String>,
    backend: OnceLock<Backend>,
}

impl Runner {
    pub fn new(container: bool, image: Option<String>) -> Self {
        Self {
            container,
            image,
            backend: OnceLock::new(),
        }
    }

    pub(super) fn backend(&self) -> Result<&Backend, String> {
        let want = if self.container {
            Want::Container
        } else {
            Want::Auto
        };
        if let Some(backend) = self.backend.get() {
            return Ok(backend);
        }
        let backend = Backend::choose(want, self.image.as_deref())?;
        Ok(self.backend.get_or_init(|| backend))
    }

    pub(super) fn open(&self, item: &Item, session: &str) -> Result<Workspace<'_>, String> {
        let Format::Code { exercise } = &item.format else {
            return Err("this prompt has no program".into());
        };
        let backend = self.backend()?;
        let digest = key(exercise);
        let dir = bank::item_dir(&bank::bank_dir()?, &digest)?;
        if let Some(files) = builtin(exercise) {
            if exercise::require_current(&dir, backend).is_err() {
                let scratch = store::Scratch::new(&std::env::temp_dir())?;
                let source = scratch.path().join(exercise.trim_start_matches("builtin:"));
                for (file, text) in files {
                    let path = source.join(file);
                    std::fs::create_dir_all(path.parent().expect("bundle parent"))
                        .map_err(|e| e.to_string())?;
                    store::write_atomic(&path, text)?;
                }
                let report = gate::run_gate(&source, scratch.path(), &store::now_iso(), backend)?;
                if report.attestation.digest != digest {
                    return Err("unexpected embedded exercise digest".into());
                }
                let body = report.persist(&source)?;
                if !report.attestation.holds() {
                    return Err(format!(
                        "sample exercise validation failed: {:?}",
                        report.attestation.rejection
                    ));
                }
                if let Some(e) = body["bank_failed"].as_str() {
                    return Err(e.to_string());
                }
            }
        }
        if exercise::require_current(&dir, backend)? != digest {
            return Err("bank entry does not match the requested exercise".into());
        }
        let task = exercise::load(&dir)?;
        if task.task.concept_id != item.node {
            return Err(format!(
                "this exercise belongs to {}, expected {}",
                task.task.concept_id, item.node
            ));
        }
        store::component(session)?;
        let root = store::state_dir()?
            .join("study")
            .join(session)
            .join(&digest);
        let work = root.join(WORK);
        if !work.exists() {
            std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
            attempt::open(&dir, &root, backend)?;
        }
        if work.is_symlink() || !work.is_dir() {
            return Err("expected a workspace directory".into());
        }
        Ok(Workspace {
            backend,
            dir,
            root,
            task,
        })
    }
}

pub(super) struct Workspace<'a> {
    backend: &'a Backend,
    dir: PathBuf,
    root: PathBuf,
    task: exercise::Task,
}

impl Workspace<'_> {
    pub fn present(&self) -> Result<Value, String> {
        let work = self.root.join(WORK);
        let mut files = Vec::new();
        browser::collect_files(&work, &work, &mut files)?;
        let instructions = std::fs::read_to_string(self.dir.join("instruction.md"))
            .map_err(|e| format!("could not read exercise instructions: {e}"))?;
        Ok(json!({
            "instructions":instructions, "files":files, "workspace":work,
            "can_run":self.task.workspace.run_cmd.is_some(), "backend":self.backend.name(),
            "guidance":self.task.task.guidance_level,
        }))
    }

    pub fn save(&self, files: &BTreeMap<String, String>) -> Result<(), String> {
        let work = self.root.join(WORK);
        let mut paths = Vec::new();
        for (path, body) in files {
            let p = gate::safe_join(&work, path)?;
            if !p.is_file()
                || p.metadata().map_err(|e| e.to_string())?.len() > 256 * 1024
                || body.len() > 256 * 1024
                || body.contains('\0')
                || !std::fs::read_to_string(&p).is_ok_and(|s| !s.contains('\0'))
            {
                return Err(format!(
                    "expected an editable starter file up to 256 KiB: {path}"
                ));
            }
            paths.push((p, body));
        }
        for (path, body) in paths {
            store::write_workspace(&path, body)?;
        }
        Ok(())
    }

    /// Run on a copy. A demo command may produce files or mutate its input,
    /// but it must not replace the work that will be submitted.
    pub fn run(&self) -> Result<Value, String> {
        let cmd = self
            .task
            .workspace
            .run_cmd
            .as_deref()
            .ok_or("this exercise has no example command")?;
        let deps = deps::require(&self.task.deps, deps::Runtime::of(self.backend))?;
        let scratch = store::Scratch::new(&std::env::temp_dir())?;
        gate::copy_dir(&self.root.join(WORK), &scratch.path().join(WORK))?;
        let out = self.backend.run(
            &Job::new(
                scratch.path(),
                &[(WORK, Access::Write)],
                WORK,
                cmd,
                self.task.limits.learner_secs,
            )
            .with_deps(deps.as_deref()),
        )?;
        Ok(
            json!({"exit":out.exit_code, "stdout":out.stdout, "stderr":out.stderr,
            "timed_out":out.timed_out, "truncated":out.truncated, "seconds":out.elapsed_secs}),
        )
    }

    pub fn grade(&self, day: i64) -> Result<(crate::progress::Review, Value), String> {
        // Keep even non-hidden checkers and their build products off the
        // live document the browser will display after submitting.
        let att = attempt::grade_copy(&self.dir, &self.task, &self.root, self.backend)?;
        let review = att.review(&self.task, day).ok_or_else(|| {
            format!(
                "the checker could not judge this attempt. No grade was recorded. {:?} {}",
                att.verdict, att.check_stderr
            )
        })?;
        let reward = att.reward.as_deref().and_then(|s| Reward::parse(s).ok());
        Ok((
            review,
            json!({"verdict":browser::verdict_tag(&att.verdict), "reward":reward,
            "stderr": att.check_stderr}),
        ))
    }
}
