---
name: benkyou
description: Run a local study session with Benkyou. Use for a learner who wants to study a subject over time, practice algorithms or other performances, learn from their notes, prepare for a deadline, make Anki cards, or continue a Benkyou course. Supports prerequisite assessment, worked examples, retrieval, self-assessment, executable problems and review.
---

# Benkyou

Help the learner do the work. Benkyou keeps the evidence, selects activities
and grades the responses it can check. You supply the subject knowledge,
questions and coaching. The binary holds no API key and calls no model.

## Getting started

Check `benkyou --version` and `benkyou --help`. This file documents benkyou
0.6.x. Prefer the executable built from the checkout containing this skill.
From its root, `cargo build --release --locked` produces
`./target/release/benkyou`. Use that path in place of `benkyou` below.
For an installed copy, `cargo install --path . --locked` installs from the
checkout. The matching release tag is `v0.6.0` once published. Use the
binary's help if the installed commands differ. Never simulate a saved result.

1. Identify the learner's goal, background, material, preferred way to practice
   and available time from the conversation. Ask only for information that
   changes the session. A learner asking for a quick drill can start directly.
2. Run `benkyou goals`. If a goal matches, inspect `benkyou overview GOAL`.
   Resume unfinished work. Keep existing ids and progress.
3. For a new set, use the smallest format that fits. Paste pairs, construct
   a course, or try `benkyou samples` and `benkyou init NAME --sample mandarin`
   (also `chemistry` and `algorithms`). `init` creates a new copy with blank
   assessment. It refuses to overwrite a goal.
4. Offer the local browser room with `benkyou study GOAL --minutes 20` or
   conduct the session conversationally with `benkyou next GOAL --minutes 20`.
   Use the learner's requested duration. Only executable work needs a runner.

## Conduct a session

Present one activity at a time. Use the tool's `phase` and `actions`. Do not
look up the answer key or solve a live exercise for the learner. Respect a
request for explanation or a worked example. Record assistance honestly.
Send `--revision TOKEN` with each mutation, using the most recent response.
If the session changed, reread it before applying anything.

| Phase | How to teach |
|---|---|
| `question` with a lesson | Present the example, check that the learner is ready and use `--continue`. Reading carries no grade. |
| `question` with a prompt | Give the prompt and visible choices, pieces, units or source. Wait for an answer. Use `--answer TEXT`, passing a choice's text or a JSON array of ordered pieces. Quote answers as data. |
| `question` with code | Show the instructions and the printed workspace path. Let the learner edit. `--run` tries visible examples. `--submit` grades the current work. |
| `rating` | Show the rubric and sample after the learner responds. Ask for a self-assessment. Use `--rate again`, `--rate hard` or `--rate good`. Do not invent their rating. |
| `feedback` | Explain one concrete success or misconception. A failed program can be revised with `--retry`. Use `--continue` to ask the planner for the next step. |
| `changed` | The active material changed. Preserve the old draft before closing the session with `--finish`. |
| `summary` | Discuss successes, unresolved items, next review and the optional `follow_up` brief. Use `--new` for another session the same day. |

`--hint` records assistance and `--reveal` records a miss. `--skip` moves on
without grading. `--draft TEXT`, `--note TEXT`, `--star` and `--unstar` save
edits. Stopping between turns preserves the session. `--finish` closes it and
discards an unanswered text draft. Each goal has one active session.

Mixed mode brings due work, new material and a spaced retry together.
Use `topics GOAL` to check available topics and what blocks a dependent.
`--topic ID` on `study` or `next` focuses on that topic, including familiar
material by default. Finish the current session before changing focus.
`--mode review` selects due and starred material. `--mode extra` adds familiar
activities. `--size` is a maximum for live study. `benkyou session GOAL` is a
separate concept planner that may repeat a topic to fill its requested size.

## Write activities for any subject

Use `benkyou schema --study --sample chemistry` for a working course and
`benkyou schema` for the base graph. For quick recall sets, put one
`question :: answer` or tab-separated pair per line in a UTF-8 file and use
`benkyou init NAME --pairs FILE --title "Study goal"`. For a structured course,
write JSON with `goal`, `nodes`, `edges` and `items`, then use
`benkyou init NAME --from FILE`. `state` is optional.

Plan backward from a real performance. A novice may benefit from a short
worked example, a guided check and a new application. Someone who already
knows the idea can begin with a transfer problem. Include enough independent
practice for the time budget. Mix formats only when the skill calls for them.

Each item has a unique `id`, a topic id in `node`, a `prompt`, and `kind`.
Optional fields are `seconds`, `hint`, `explanation` and `source`. Give stable
ids to topics and questions. Use a new id for a new question. Supply the
additional fields below.

| Kind | What to write |
|---|---|
| `lesson` | `body` with one concrete example. Keep it short. |
| `recall` | `answers` with acceptable spellings. Set `case_sensitive` for symbols and names where case matters. Do not strip meaningful tone marks. |
| `choice` | `choices` of distinct strings, plus the exact correct text in `answer`. The room shuffles options. Make each distractor diagnostic. |
| `number` | Numeric `value`, optional absolute `tolerance` and a displayed `unit`. Verify the arithmetic and specify rounding. No automatic unit conversion. |
| `sequence` | Ordered `parts` and optional `separator`. Use an empty separator for a sentence without spaces. Avoid a task with several equally correct orders. |
| `self` | `rubric` of observable criteria and optionally a `sample` response. Use for conversation, a proof, a diagram, an explanation or physical practice. |
| `code` | `exercise` containing the full digest of a locally validated exercise for this topic. |

Ground the content in the learner's material and reliable sources. Check the
keys and alternate answers. Keep answers and worked reasoning in the feedback
fields. Avoid revealing later answers in a question. The program cannot hear
a learner speak or judge unrestricted prose.

### Extend an existing set

Use `benkyou order GOAL --kind study --node ID --count 3` or the recap's
`follow_up`. It supplies the prerequisites, latest result, existing prompts
and a contract for the new material. Omit `--node` to request scheduler
selection. A completed course can still be extended using an explicit id.

Write an array of new items or an object with `items`, optional `nodes` and
optional `edges`. Newly added edges must lead to new nodes. Use
`benkyou add GOAL --from FILE --preview`, inspect the result, then apply
with `benkyou add GOAL --from FILE`. You can also append `--pairs FILE`.
Finish a live generated probe before replacing it. `benkyou export GOAL`
prints a course with answer keys and a fresh assessment. Notes, drafts,
programs and exercise bank files stay local.

## Graph and interview

- Use one topic per observable outcome. A `requires` link goes from prerequisite
  to dependent and must be acyclic. `helps` is advisory. Practicing the target
  of `encompasses` gives indirect credit to its source. `needs_goals` contains
  integer indices into the source's `goals`.
- Include a short `probe`, observable `goals`, `cost_minutes`, `relevance` and
  `provenance` (`llm`, `user` or `job_desc`). Use `fact`, `concept` or `context`
  for knowledge. Use `skill` or `tool` for performance. Set `gradable: false`
  when a script cannot judge it, such as a conversation or drawing.
- Preview repairs with `benkyou validate GOAL --preview`. Applying `validate`
  rewrites the file. Review duplicates, dangling edges, relevance below 0.3,
  the 150-topic graph cap, cycles, inactive evidence and reopened topics.
  Resolve cycles yourself. Repairs that orphan authored activities are blocked.
  Large independent pair lists can be studied without pruning.
- Use `seed GOAL --known a,b --unknown x` for the learner's stated background.
  Claims set priors. Unknowns can retract known dependents. Inspect
  `retracted`, `conflicts` and `missing`.
- `ask GOAL` selects a probe. Present it without coaching. Use
  `record GOAL NODE pass|partial|fail|skip` for the observed answer.
  `partial` establishes prerequisites and leaves the topic unresolved.
  `skip` flags a bad probe. Use `order GOAL --kind probe` to rewrite it.
  On `reask` present a different instance and record the second verdict.
  `ask GOAL --node ID` targets an explicit probe.
- `fringe`, `plan` and `order` use practice alongside interview evidence.
  A passed interview can settle knowledge. A performance still needs direct
  evidence. A self-check on a machine-gradable skill is diagnostic. A direct
  miss can reopen a topic. A hint, a partial score and indirect credit alone
  cannot complete it.
- Use `practice GOAL NODE SCORE` for a real performance outside the session
  with a defensible score from zero to one. Avoid double-recording an attempt
  already graded through `next`, `study`, `grade --goal` or `serve --goal`.

## Build a checked exercise

Use `benkyou order GOAL --kind exercise --node ID` or an exercise brief.
Follow the returned `guidance_level`. A worked example shows the whole
solution, a faded one leaves the final steps, and a blank task asks for an
independent solution. After a guided pass, offer a less guided variant.
Use a new problem to test transfer after an independent pass.

1. Create `task.toml` using the nesting in `write.task_toml`. Set a unique
   task id and the exact `concept_id`. Write clear instructions in
   `instruction.md`. Specify input, output, constraints, tie breaking, order,
   empty cases and what the checker will evaluate.
2. Put the learner's files and visible examples in `setup/`. An optional
   `[workspace] run_cmd` runs from the workspace. Put a complete reference
   solution in `solution/solve.sh`. It runs with the workspace as its current
   directory, without access to `check/`.
3. The checker runs from the parent directory with `work/`, `check/` and `out/`.
   Test on new data. Use a JSON encoder for `out/reward.json`. Each required
   dimension must be numeric from zero to one. Every required dimension must
   reach one for a pass. Use a string `detail` for helpful feedback. A healthy
   checker exits zero even when the learner is wrong. Handle learner syntax
   and output errors explicitly. A broken checker gets no learner grade.
4. Write at least one `[[known_bad]]` entry with a unique `id`, a `trap` that
   names the misconception and a `files` map with a plausible wrong answer.
   Each must differ from the starter and other candidates. A timeout or crash
   cannot establish that a checker discriminates. Also check an independently
   written correct solution.
5. Run `benkyou gate DIR`. Inspect the JSON and exit status. The solution must
   pass, the starter must fail, and every wrong answer must fail cleanly.
   The gate banks validated work, records runner and content identity and
   revokes a stale pass on a failed recheck. Re-gate after edits, changing
   runtime or upgrading from older runner semantics. Never forge a sidecar.
6. Attach the full `banked.digest` as a `code` item using `add`. For a separate
   workspace use `attempt DIR_OR_DIGEST` and `grade DIR_OR_DIGEST --goal GOAL`.
   `--work DIR` refers to the parent of `work/`. `serve` opens a fixed queue
   of exercises. `items --concept ID` lists banked tasks. Review verdicts
   including `CheckBroken` and `Timeout` before discussing the result.

### Runtime

The tool targets Unix. Linux can use bubblewrap. Docker or Podman can provide
a container. `runner` reports container status. `runner --pull` downloads the
image. Use `--container` and `--image REF` consistently when specified. The
study room requires isolation for code. Never select `--unsafe-host` on your
own initiative. It runs scripts with the user's account permissions.

Jobs run offline. Ship fixture data with the exercise. Use exact Python wheel
pins in `[deps]`, e.g. `python = ["pandas==3.0.5"]`, then `warm DIR` for the
chosen backend. This can access a package index. Host warming uses `uv`.
Container warming uses `pip`. A virtual environment in the learner's home
is invisible during grading. A sandbox runtime depends on the host's `/usr`.
Containers record the resolved image. Neither provides an aggregate disk
quota. Hidden grading protects against accidental exposure to tests, and
learner code may be able to read the checker during execution.

## Optional Anki cards

Use `order GOAL --kind cards`. Choose at most one card per concept and role
(`definition`, `application`, `contrast`, `cloze`). Keep each answer short.
For a cloze, use `{{c1::text}}`. Preview with `cards FILE --deck DECK`.
Only use `--push` when the learner has authorized writing the collection.
AnkiConnect defaults to `127.0.0.1:8765`. Use `--anki-addr HOST:PORT` or
`BENKYOU_ANKI_ADDR` for a different endpoint.

Use a separate deck for each goal. Deck, concept id and role determine
identity. A legacy note can be migrated in place only when the match is
unambiguous and every card belongs to that deck. Report conflicts to the
learner without making duplicate notes.

## Local files

Keep `NAME.json`, `NAME.fluency.json` and `NAME.session.json` together.
The default directory is `$XDG_DATA_HOME/benkyou/goals` or
`~/.local/share/benkyou/goals`. Explicit JSON paths work too. Preserve the
local exercise bank under `benkyou/items` and any valuable workspaces under
`$XDG_STATE_HOME/benkyou` (usually `~/.local/state/benkyou`). Personal progress
is plain text. Keep the tokenized study URL, notes and personal answers local
unless the learner asks to share them.
