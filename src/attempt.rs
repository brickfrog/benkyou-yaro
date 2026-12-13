//! The learner-facing loop.
//!
//! `gate` proves an exercise is sound before it is ever shown; this runs the learner's
//! own solution against that same grader. `open` materialises a workspace from
//! `setup/`, and `grade` scores whatever was left in it.
//!
//! They are two commands rather than one because the learner does the work in
//! between — in their own editor, on their own clock. See DESIGN.md §3.

use crate::progress::{Review, Source};
use std::fs;
use std::path::{Path, PathBuf};

use crate::exercise::{self, Task, Verdict};
use crate::gate::{copy_dir, CHECK, OUT, WORK};
use crate::run::{Access, Backend, Job};

/// The result of grading one attempt.
///
/// Carries the reward file's text because a hidden grade destroys the directory it
/// was written in: the detail the learner is owed has to survive the cleanup.
pub struct Attempt {
    pub digest: String,
    pub submission: String,
    pub verdict: Verdict,
    pub reward: Option<String>,
    pub check_stdout: String,
    pub check_stderr: String,
}

/// Materialise a workspace. Copies `setup/` and nothing else: `solution/` and
/// `check/` never reach the learner's directory, so the answer is not sitting next to
/// the file they are editing.
///
/// That is the whole of the guarantee, and it is worth being exact about. During
/// grading the check scripts are staged beside `work/` and the verify command runs
/// with that directory as its cwd, so code the learner wrote can read `check/` while
/// it executes — and the Python graders import the learner's module into the grading
/// process itself, which no directory layout can undo. The sandbox bounds what that
/// code can reach of the *machine*; it does not pretend to hide `check/` from a job
/// that must be able to run it. Confidentiality here is a convenience against
/// stumbling onto the answer, never a defence against going to look for it — which is
/// why `verify.hidden` exists and grades in a directory the learner never sees.
///
/// Refuses an exercise the gate has not validated, and one edited since it was.
/// That rule is the whole difference between an exercise and a model's guess at
/// one, so it lives here rather than in the CLI, where only one caller would
/// honour it.
///
/// Refuses a workspace that already holds files rather than overwriting one — the
/// thing at risk here is unsaved work.
pub fn open(exercise_dir: &Path, root: &Path, backend: &Backend) -> Result<PathBuf, String> {
    exercise::require_current(exercise_dir, backend)?;
    let work = root.join(WORK);
    let occupied = fs::read_dir(&work)
        .map(|mut d| d.next().is_some())
        .unwrap_or(false);
    if occupied {
        return Err(format!(
            "{}: workspace already has files in it; grade it, or delete it to start over",
            work.display()
        ));
    }
    copy_dir(&exercise_dir.join("setup"), &work)?;
    Ok(work)
}

/// Grade whatever the learner left in the workspace.
///
/// With `verify.hidden`, grading happens in a throwaway directory that is deleted
/// before this returns: hidden cases must not become readable merely because the
/// learner asked for a grade, and a checker copied next to their work would hand
/// over the reference on the first run. Without it, the run is left beside their
/// workspace to be picked over.
///
/// A visible checker can write build products into `work/`. Both browser
/// editors use a separate copy to preserve the learner's working tree.
///
/// Refuses an ungated or edited exercise for the same reason [`open`] does, and with
/// more at stake: a grader nobody proved discriminating would still write a score into
/// the learner's fluency, where it decides what they are shown next.
pub fn grade(
    exercise_dir: &Path,
    task: &Task,
    root: &Path,
    backend: &Backend,
) -> Result<Attempt, String> {
    grade_workspace(exercise_dir, task, root, backend, task.verify.hidden)
}

pub(crate) fn grade_copy(
    exercise_dir: &Path,
    task: &Task,
    root: &Path,
    backend: &Backend,
) -> Result<Attempt, String> {
    grade_workspace(exercise_dir, task, root, backend, true)
}

fn grade_workspace(
    exercise_dir: &Path,
    task: &Task,
    root: &Path,
    backend: &Backend,
    private_copy: bool,
) -> Result<Attempt, String> {
    let digest = exercise::require_current(exercise_dir, backend)?;
    let work = root.join(WORK);
    if !work.exists() {
        return Err(format!("{}: no workspace here yet", work.display()));
    }
    if work.is_symlink() || !work.is_dir() {
        return Err(format!(
            "{}: expected a workspace directory",
            work.display()
        ));
    }
    if !private_copy {
        return grade_in(exercise_dir, task, root, backend, digest);
    }
    let sealed = crate::store::Scratch::new(&std::env::temp_dir())?;
    copy_dir(&work, &sealed.path().join(WORK))?;
    grade_in(exercise_dir, task, sealed.path(), backend, digest)
}

/// Run the grader against a prepared root. `check/` is re-copied and `out/` cleared
/// every time: the grader is not the learner's to edit, and a stale reward file must
/// never be read as a fresh result.
fn grade_in(
    exercise_dir: &Path,
    task: &Task,
    root: &Path,
    backend: &Backend,
    digest: String,
) -> Result<Attempt, String> {
    let submission = crate::digest::workspace(&root.join(WORK))?;
    let deps = crate::deps::require(&task.deps, crate::deps::Runtime::of(backend))?;
    let check = root.join(CHECK);
    let out = root.join(OUT);
    let _ = fs::remove_dir_all(&check);
    let _ = fs::remove_dir_all(&out);
    copy_dir(&exercise_dir.join("check"), &check)?;
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let outcome = backend.run(
        &Job::new(
            root,
            &[
                (WORK, Access::Write),
                (CHECK, Access::Read),
                (OUT, Access::Write),
            ],
            "",
            &task.verify.cmd,
            task.limits.check_secs,
        )
        .with_deps(deps.as_deref()),
    )?;
    let reward = crate::gate::read_reward(&out, &task.verify.reward)?;
    let verdict = exercise::grade(
        &task.verify,
        outcome.exit_code,
        outcome.timed_out.then_some(task.limits.check_secs),
        reward.as_deref(),
    );

    Ok(Attempt {
        digest,
        submission,
        verdict,
        reward,
        check_stdout: outcome.stdout,
        check_stderr: outcome.stderr,
    })
}

/// What an attempt is worth as practice, or `None` when the run says nothing about
/// the learner at all.
///
/// A broken grader is the author's fault and must not decay anyone's fluency. A
/// timeout is the learner's: an infinite loop is a failed attempt, not a failed
/// harness.
pub fn practice_score(verdict: &Verdict) -> Option<f32> {
    match verdict {
        Verdict::Pass => Some(1.0),
        // Partial credit is the *worst* gating dimension, not the average: passing
        // three checks and failing one is not three quarters of a solved kata.
        Verdict::Fail(dims) if dims.is_empty() => Some(0.0),
        Verdict::Fail(dims) => Some(
            dims.values()
                .copied()
                .fold(f32::INFINITY, f32::min)
                .clamp(0.0, 1.0),
        ),
        Verdict::Timeout(_) => Some(0.0),
        Verdict::CheckBroken(_) => None,
    }
}

impl Attempt {
    pub fn review(&self, task: &Task, day: i64) -> Option<Review> {
        Some(Review {
            source: Source::Exercise,
            item: self.digest.clone(),
            submission: self.submission.clone(),
            score: practice_score(&self.verdict)?,
            assisted: task.task.guidance_level != exercise::Guidance::Blank,
            guidance: Some(task.task.guidance_level),
            day,
            interval: None,
            scheduled: None,
            implicit_days: 0,
            memory: None,
            rating: None,
            drill: None,
        })
    }

    pub fn credit(
        &self,
        goal: &Path,
        task: &Task,
    ) -> Result<Option<crate::progress::Credit>, String> {
        self.review(task, crate::store::today())
            .map(|review| crate::progress::record(goal, &task.task.concept_id, review))
            .transpose()
    }
}
