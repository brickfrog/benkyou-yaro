# benkyou-yaro

Study a subject in short, resumable sessions. Pick a time budget, work through one
prompt at a time, get feedback, then see what is due next. Benkyou stores courses,
notes and progress on your machine. The study room runs locally and needs no model,
API key or account.

## Try a session

From this checkout, with stable Rust on a Unix system, run

```sh
cargo build --release --locked
./target/release/benkyou study
```

The command opens your browser and prints a private loopback URL. Keep the
terminal running. Use the power button in the library or Ctrl+C to stop it.
`--no-open` prints the URL without launching a browser. The study room bundles
its own interface, illustrations and starter material.

| Try this set | What you'll do |
|---|---|
| Ordering in Mandarin | Recall words, assemble sentences, then rehearse a café conversation against a rubric. |
| From moles to mass | Follow a worked example, calculate in both directions, then explain a unit error. |
| Index pairs in Python | Trace a dictionary, solve two array problems in an editor and explain your invariant. |

Only code activities need an [isolated runner](#running-code). Everything else
works on its own. To put `benkyou` on your path, use `cargo install --path . --locked`.
The examples below use that shorter command.

### Bring your own subject

Choose **New study set**. Paste one question and answer per line, use **Build a set**
to mix activity types, or import a JSON course. The equivalent command-line path
starts with a plain text file.

```sh
cat > music.txt <<'EOF'
How many semitones are in an octave? :: 12
Which clef puts middle C on its middle line? :: Alto clef
EOF
benkyou init music --pairs music.txt --title "Music theory"
benkyou study music --minutes 15 --size 8
```

Choose **Topics & progress** in the set's settings to see prerequisites, revisit
activities from recent sessions or practice one topic. **Notebook** lets you
search your notes and download a set's notes as text. **Export course** gives you a reusable
copy with answer keys and blank progress. A course can include worked examples,
short answers, choices, numeric tolerances and units, ordering problems, open
responses with rubrics and executable challenges.

See [Writing a course and running a session](docs/STUDY.md) for the format, review
rules, keyboard shortcuts, local storage and a complete terminal walkthrough.

### Study with an agent

The same session is available as JSON. An agent can ask one question, wait for
your answer and present the feedback from the tool. The optional
[benkyou skill](skill/SKILL.md) explains how to author material, assess an existing
background, prepare exercises and extend a course. Use the skill and binary
from the same checkout. This tree targets **0.7.0-dev.1**.

```sh
benkyou init cafe --sample mandarin
benkyou next cafe                 # first activity
benkyou next cafe --continue      # finish the worked example
benkyou next cafe --answer tea
benkyou next cafe --continue
benkyou overview cafe
benkyou study cafe                # continue the same session in the browser
```

**Plan more practice** on a recap creates a brief for a tutor. Inspect it, copy it
or download it. Sharing is manual. For a particular topic, `order` gives a similar
request with the prerequisite context and prompts already in the set.

```sh
benkyou order cafe --kind study --node drinks --count 3
# Have the tutor write three activities to additions.json.
benkyou add cafe --from additions.json --preview
benkyou add cafe --from additions.json
```

## Existing graphs and assessment

A goal file contains a target, topics, prerequisite links and interview state.
Older graphs open directly in `study`. Topics without activities use their
existing probe and goals as a self-check, or a matching validated exercise
from the local bank. A self-check on a machine-gradable skill is diagnostic.
It cannot complete that skill for you.

| Command | Purpose |
|---|---|
| `goals`, `overview GOAL`, `topics GOAL`, `notes GOAL` | List goals, check the schedule, find a topic or read your notebook. |
| `schema`, `schema --study` | Print a working graph or a complete course. |
| `validate GOAL --preview` | Inspect repairs, cycles, inactive progress and reopened topics without rewriting the goal. |
| `seed GOAL --known a,b --unknown x` | Start an interview from stated background. |
| `ask GOAL`, `record GOAL NODE pass` | Select a probe, then record `pass`, `partial`, `fail` or `skip`. |
| `fringe GOAL`, `plan GOAL TARGET --budget-mins 90` | Inspect available topics or build a prerequisite-closed plan. |
| `order GOAL --kind study` | Request activities for a topic. Other kinds are `exercise`, `cards` and `probe`. |
| `study GOAL`, `next GOAL` | Run the actual session in a browser or step through it as JSON. |
| `session GOAL --size 5` | Print the older concept-level practice plan. A single available concept can repeat here. |

Use `validate` without `--preview` to apply mechanical repairs. The graph
repair policy prunes relevance below 0.3 and caps the graph at 150 topics.
It reports cycles for you to resolve. It refuses to write a repair that
would strand authored activities. Large independent sets made with `init`
can be studied directly without a graph repair pass.
In `goals`, practice totals include historical records. `inactive_records`
counts records for topics no longer in the graph. `demonstrated` counts only
current topics that meet their prerequisites.

## Running code

The Python starter needs Python 3 in the selected runtime. Benkyou prefers
a working Linux bubblewrap installation (`bwrap`). It can also use Docker
or Podman with a locally available image. If using a container, first run

```sh
benkyou runner --pull
benkyou study --container
```

`runner` reports the engine and local image status. Only `--pull` fetches the
image. `--image REF` or `BENKYOU_RUNNER_IMAGE` selects another runtime. A rootless
engine uses its user mapping so files in the workspace belong to the invoking
user. Benkyou probes for a usable bind mount and checks ownership before use.

The built-in problems validate themselves locally when first opened. For an
authored exercise, the typical sequence is

```sh
benkyou gate ./exercises/example
benkyou items
benkyou attempt ./exercises/example
# Edit the files at the printed workspace path.
benkyou grade ./exercises/example --goal my-course
```

The reference solution must pass. The starter and every named wrong answer
must fail the required checks cleanly. At least one distinct wrong answer is
required. A checker error or timeout cannot validate a trap. Gating binds the
result to the exercise files and runner. A failed recheck revokes a previous
pass on that runner. **After upgrading from an older runner, re-run
`benkyou gate DIR` or `benkyou gate DIGEST` for custom exercises.** Use the
same runtime for gating and practice.

In **Build a set**, choose **Code challenge** to pick an included problem
or a validated exercise from your local bank. A JSON `code` activity uses
the full validated digest and matching topic id. For a fixed queue of programs
only, `benkyou serve DIR DIGEST --goal my-course` still works. This older editor
can fetch Monaco from a CDN and falls back to a text area. The mixed study
room has a built-in editor. The optional `[workspace]` setting
`run_cmd = "python3 solution.py"` enables **Run**. **Submit** uses the checker.

### Dependencies and limits

Code runs with a temporary home, restricted mounts, resource limits and no
network under the supported isolated backends. The sandbox sees its host
runtime under `/usr`. Containers record their resolved image id. Prepare
additional Python packages in advance with `benkyou warm DIR` or
`benkyou warm DIR --container`, using the backend selected for gating.
Use exact wheel-backed registry pins under `[deps]` in `task.toml`, such as
`python = ["pandas==3.0.5"]`. Warming uses `uv` on the host or `pip` in the
container and can contact a package index.

Review unfamiliar checkers. The runner has no aggregate disk quota, and
learner code may see the checker while it runs. This is a personal learning
tool. The legacy `--unsafe-host` switch runs scripts with your account's full
permissions. The study room and `next` always require isolation for code.

## Optional Anki review

For study sets, `benkyou anki vocab` previews recall notes offline. Add
`--push` to write them, `--pull` to refresh the queue in **Course health**
or `--use-anki` to hand off reviews after a local pass. `--local` returns
to built-in scheduling. [How the handoff works](docs/STUDY.md#reviewing-recall-questions-in-anki).

`benkyou cards cards.json --deck Benkyou::Music` previews notes. Add `--push`
to write to AnkiConnect. Use a distinct deck per course. A note's identity
uses its deck, concept id and role. An unambiguous legacy note in that deck
can be updated in place, preserving its review history. Conflicting matches
are reported for inspection.

For a remote machine, run `benkyou study --port 43117 --no-open` there and
forward the browser port with `ssh -L 43117:127.0.0.1:43117 host`. Open the
printed URL locally. Keep its token private. To reach a local AnkiConnect
from the remote host, use a reverse tunnel such as
`ssh -R 8765:127.0.0.1:8765 host`. `--anki-addr HOST:PORT` or
`BENKYOU_ANKI_ADDR` selects a different endpoint.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The runner suites can skip missing runtimes. A release check requires both
and the [browser tests](docs/STUDY.md#testing-the-interface).

```sh
BENKYOU_REQUIRE_SANDBOX=1 BENKYOU_REQUIRE_CONTAINER=1 cargo test --locked -- --nocapture
```

For releases, keep the manifest, lockfile, README and skill version in sync.
Raise the minor version when the command contract changes. Tag the verified
commit and publish the matching skill and binary together.

[DESIGN.md](DESIGN.md) preserves the original design rationale and research notes.
