# Studying with Benkyou

## One session from start to finish

Run `benkyou study`. Choose the clock to set a target, then open a starter or one
of your own sets. The defaults are 20 minutes and 12 activities. The allowed
ranges are 1–480 minutes and 1–100 activities.

- **Mixed** prioritizes due work and introduces material whose prerequisites
  are available. New work follows the author's order where possible. In a
  backlog every third slot favors new work. A worked example can lead
  straight to a question. A missed or assisted answer may come back once,
  ideally after two other activities.
- **Review** includes due questions and anything you starred. A brand new
  set usually has no reviews.
- **Extra practice** also offers previously seen material between due dates.
  Early correct answers keep their scheduled date.

The plan uses the larger of the estimated time spent and active browser time.
It can offer one activity longer than the target. You can finish the current
problem. An empty queue ends a session early. The timer pauses when the tab
is hidden or you choose **Pause**. The terminal uses estimates.

For alphabetic recall, a single spelling slip or a missing accent may
trigger one confirmation before grading. The key remains hidden. Correct
the text or submit it again to record the miss. The CLI stays on the same
question with `prompt.spelling_check`. Capitalization-sensitive items,
numbers, hinted attempts and short symbols use strict grading.

Type your answer before checking. A hint marks that attempt as assisted.
**Show answer** records a miss. **Skip** moves on without a grade. For a spoken
answer, a drawing, a proof or another open task, do the work and write a brief
response. The app then shows the rubric. Choose **Again** for a miss, **Hard**
for partial success, **Good** for a full answer or **Easy** for an effortless
full answer. Your judgment is labeled
separately. The tool cannot hear pronunciation or judge free-form reasoning.

Use the star to request another look. Notes stay with the question and appear in
**Notebook**. Search by subject, prompt or note. The download icon saves
all notes and starred prompts from that set as private plain text.
Pause or return to **All sets** to keep your place, including an
unsubmitted draft. **Finish** closes the session and discards the current text
draft. Prior submissions and saved notes survive. A recap lists the activities,
unresolved questions, next review and an optional **Plan more practice** brief.
You decide whether to share the brief. Read it first, as it includes your goal,
topic, prompts and a recent result.

### Find a starting point

Choose **Placement check** on a starter or from a linked set's settings.
For an imported course, choose **Check my level first**. Sorting is optional.
**Familiar** raises the priority of checking a claim. **New to me** records
a gap and sets aside dependent topics for study. Leave a topic undecided if
you are unsure. Placement never overwrites an active practice prompt.

Answer each probe aloud, on paper or in the scratch field. Scratch text
stays in the current tab. A topic name can give away the answer, so the
question screen hides it until you choose **Check myself**. That also
reveals the objectives and any worked answer. Comparing a response records
no grade. Judge your own work, or use **I don’t know** to record a miss.
**Question is unclear** flags the prompt for rewriting without grading
the learner.
The app shows how many still-undecided topics each verdict can resolve.
A partial answer can establish prerequisites. When an edge needs only
some objectives, passing the child cannot prove the entire parent.

You can see your starting point early, leave and resume, or continue until
the assessment stops. A knowledge topic established through placement moves
out of Mixed until direct practice begins. Use **Extra practice** to revisit
it. Placement creates no review dates. Passing a skill probe still leaves
the actual performance to do.

`benkyou placement cafe` reports the next probe, counts and frontier from
the same data used by `seed`, `ask`, `record` and `fringe`. A second tab
or a terminal that changes the assessment invalidates stale answers.

### Course health and authoring requests

Open **Course health** from the set's settings or topic map. The same view
is available as `benkyou agenda cafe`. It highlights the accessible topics
with the largest dependent groups and counts up to five consecutive
attempts that needed help or missed. Diagnostics and skips do not count.
Use **Practice** to focus on a topic.

The estimate adds the authored minutes of each unfinished topic. It divides
that sum over UTC days through the target date, including today. It excludes
future review time. **Edit details** sets the date. If the course has
available work and the estimate is at least one minute per day, start
a mixed session with that budget from **Course health**. The session
limit is eight hours. Unfinished sets with
target dates appear first after sessions in progress. A free-form deadline
in an older file can still be read. Use `YYYY-MM-DD` to get a daily pace.

Compare your own predictions with the next direct assessment of the same
probe. The latest prediction before an answer wins. A placement self-check
is your own judgement. A blank rate means there are no paired answers yet.
Old beliefs, inferred passes, skips and partial results never fill in missing
data.

**Download course brief** collects missing performances, new variants,
skipped probes and optional enrichment for topics with fewer than two
questions. It includes the goal, public prompts, objectives, request types
and argument lists for `benkyou order`. The download leaves out the rest of
the report and your private learner data. Nothing is sent automatically.

### Keeping a set current

Choose the gear beside a set, then **Edit set**. **Edit details** changes
the display title, description and target date. The terminal name stays
the same. Correcting an activity preserves its id, notes and review date.
Use **Add activities** for a different task. Finish the current prompt before
editing it. If someone edits the course in another tab, reopen the editor
before saving.

**Archive** hides an activity from study and export. Restore it under
**Archived activities**. **Delete** permanently removes that activity's
material. Existing notes and past attempts remain. The deleted activity id
and any removed topic id stay reserved for that history. A required checkpoint or
the last check on a linked topic needs a replacement in the course definition.
A standalone topic disappears with its last question. Restore the question
before an attached lesson.

**Archive set** moves a set to **Archived sets** in the library. It is still
available by name in the terminal. **Delete set** instead moves a stored
set and its practice and session files into **Local Trash**. Restore them
from the library. An existing set with the same name is preserved and the
restored copy gets a fresh identifier. The backup in the data directory's
`trash/` folder includes private notes. Banked programs and code workspaces
stay in place. An arbitrary file opened by path cannot be deleted here.

### Practice a single topic

Open a set's settings or its recap and choose **Topics & progress**. You can
see which prerequisites remain, practice a single available topic, and check
the seven most recent sessions. Choose **View activities** to see each prompt
and its result, then **Practice topic** to revisit a skill. Older sessions keep
their totals. Larger sets have a topic search field.
Finish any active session before switching to a focused one.

`benkyou topics cafe` prints the same information. Use
`benkyou next cafe --new --topic drinks` or `benkyou study cafe --topic drinks`.
Choosing a topic defaults to extra practice. Set `--mode review` to restrict
the topic to due and starred questions. Prerequisites apply in every mode.

### Keyboard

| In the study room | Action |
|---|---|
| Enter in a short answer | Check the answer. Input composition is respected. |
| 1–9 outside an input | Select a multiple-choice answer. |
| Ctrl/Cmd + Enter | Activate the main button, including **Submit** in the code editor. |
| Ctrl/Cmd + S | Flush pending edits. |
| Esc | Pause or close an open dialog. |
| Tab in the editor | Insert four spaces or indent selected lines. Shift + Tab unindents selected lines or leaves the editor when nothing is selected. |

For a fixed list of directories or exercise digests, `benkyou serve` uses the
same editing shortcuts. In that queue Ctrl/Cmd + Enter runs examples and
Ctrl/Cmd + Shift + Enter submits. Both editors work offline.

## A terminal session

The browser and terminal share a session per goal. Each `next` response shows
the current `phase`, available `actions` and `revision`. Use `--revision TOKEN` from
the response you saw when multiple tabs or tools may be writing. A stale request
fails before grading or applying edits.

For a tutor planning a fixed number of turns, `benkyou session GOAL` lists
topics in rotation. It can repeat a topic to fill the requested size.
Automatic `order` selection uses the same rotation. Both respect the study
room's locks, local due dates and new questions on a familiar topic. The
live `next` and `study` planners also choose specific activities, space out
retries and stop when the time or activity limit is reached. In `goals` use
`inventory` for the live queue. Top-level practice totals include earlier
versions of the course.

```sh
printf 'Capital of Kenya :: Nairobi\nCapital of Peru :: Lima\n' > places.txt
benkyou init places --pairs places.txt
benkyou next places --minutes 5 --size 6
benkyou next places --draft Nai --note "Review the map" --star
benkyou next places                          # the same prompt and draft
benkyou next places --answer Nairobi
benkyou next places --continue               # leave feedback
benkyou next places --answer Lima
benkyou next places --continue               # recap
benkyou notes places
benkyou overview places
benkyou next places --new --mode review       # the starred question
benkyou next places --unstar --finish
```

| Phase | What to do next |
|---|---|
| `question` | `--answer TEXT`, `--hint`, `--reveal` or `--skip`. Use `--continue` on a lesson. |
| `question` with code | Edit files under `prompt.code.workspace`. Use `--run` if offered, then `--submit`. |
| `rating` | Compare with `prompt.rubric` and use `--rate again`, `--rate hard`, `--rate good` or `--rate easy`. |
| `feedback` | `--continue` or, after a failed program, `--retry` to revise it in place. |
| `changed` | The prompt changed or a prerequisite reopened. Recover the prerequisite or copy the draft and use `--finish`. |
| `summary` | Read the recap. Use `--new` to start again on the same day. |

Supply one action per invocation. Combine edits such as `--draft TEXT`,
`--note TEXT`, `--star` or `--unstar` with a compatible action. An empty note
removes it. A session in progress retains its plan across days. After finishing,
`next` shows the recap until the next UTC day or `--new`.

## Authoring a course

Use the browser builder for questions with optional worked examples, hints,
explanations and sources. Select **Match capitalization** for a chemical
symbol or **No spaces** for a sequence of Chinese characters.

### Bring your own notes

Choose **Paste pairs**. Paste text or load a UTF-8 file and select **Preview
questions** to see the count and first three pairs. You can override detection
in **Text format**. The terminal uses the same parser for `init` and `add`.

Open **Answer matching & timing** before importing if capitalization
matters, or to turn every row into a timed drill. For example, put
`Cobalt :: Co` and `Potassium :: K` on separate lines in `symbols.txt`.
Choose **Match capitalization** to distinguish `Co` from `CO`. For a
three-second target, choose **Fluency drills** and enter `3000` milliseconds.
Leave the practice type on **Spaced recall** for ordinary review.

```sh
benkyou init vocab --pairs export.txt --format anki
benkyou add vocab --pairs notes.md --format markdown --preview
benkyou add vocab --pairs notes.md --format markdown
benkyou init symbols --pairs symbols.txt --case-sensitive --target-ms 3000
```

| Format | Input |
|---|---|
| `auto` | Default. Checks file headers, quoting, delimiters and note markers. |
| `pairs` | One `prompt :: answer` per line. A tab takes precedence. Surround `::` with spaces when a prompt includes a name like `Vec::new`. |
| `csv` or `tsv` | Two columns. Quote fields containing separators or line breaks and double internal quotes. Optional headers include `Front,Back` or `Question,Answer,Hint,Explanation,Source`. |
| `markdown` | A `Q:` line followed by an `A:` line. Indent continuations. A separate line such as `{{c1::茶}} means {{c2::tea}}` produces two questions. Deletions with a shared number are answered together in order. |
| `anki` | Plain-text note exports. [Anki file headers](https://docs.ankiweb.net/manual/importing/text-files) identify separators, HTML and metadata columns. Use two text fields, or a cloze field and optional extra text. Basic formatting becomes plain text. Replace images and audio before importing. |

An import creates fresh questions. Media, Anki package files, review logs,
templates and scheduling data are outside this text format. If any row
fails validation, the whole operation stops before writing. Split very
large exports into sets of at most 50,000 questions and 32 MiB of expanded text.

### Linked courses

For multiple questions per topic, prerequisites or precise grading rules, use
JSON. `benkyou schema --study --sample chemistry` prints a full working example.
The same format is used by the [Mandarin](../assets/study/mandarin.json),
[chemistry](../assets/study/chemistry.json),
[Python](../assets/study/algorithms.json) and
[library data lab](../assets/study/workshop.json) starters.

Here is a small `rhythm.json` you can study with
`benkyou init rhythm --from rhythm.json` and `benkyou study rhythm`.
The optional `probe_answer` gives a learner a way to check their own
response in placement. Update it whenever you rewrite the question.
The course export includes this answer. The authoring brief omits it.

```json
{
  "goal": { "id": "rhythm", "target": "Count a bar in 4/4", "budget_hours": 1 },
  "description": "Count beats, then clap a new rhythm.",
  "nodes": [
    {
      "id": "count", "title": "Count beats", "kind": "concept",
      "probe": "How many beats does a half note take in 4/4?",
      "probe_answer": "Two beats. A quarter note lasts one beat in 4/4.",
      "cost_minutes": 3, "relevance": 1, "provenance": "user"
    },
    {
      "id": "clap", "title": "Keep a pulse", "kind": "skill", "gradable": false,
      "probe": "Clap a half note and two quarter notes over four even taps. Which beats get a clap?",
      "probe_answer": "Clap on beats 1, 3 and 4. Keep tapping on beat 2 while the first note lasts.",
      "cost_minutes": 4, "relevance": 1, "provenance": "user"
    }
  ],
  "edges": [
    {
      "from": "count", "to": "clap", "type": "requires",
      "strength": 1, "confidence": 1, "provenance": "user",
      "reason": "Count each note before performing the rhythm."
    }
  ],
  "items": [
    {
      "id": "bar", "node": "count", "kind": "lesson",
      "prompt": "Fill a bar",
      "body": "In 4/4 a quarter note lasts one beat. A half note lasts two. Two half notes fill the four beats of one bar."
    },
    {
      "id": "rest", "node": "count", "kind": "number",
      "prompt": "How many beats are left after a half note and a quarter note in this bar?",
      "value": 1, "hint": "How many beats have you used?",
      "explanation": "You used 2 + 1 beats. One beat remains."
    },
    {
      "id": "perform", "node": "clap", "kind": "self",
      "prompt": "Tap a steady beat with your foot. Clap a half note followed by two quarter notes. Describe how it went.",
      "rubric": ["You kept four even taps.", "You clapped on beats 1, 3 and 4."]
    }
  ]
}
```

### Activity reference

Every activity needs a unique `id`, an existing `node`, a `kind` and a
`prompt`. Optional fields are `seconds` (1–86400), `hint`, `explanation` and
`source`. Prompts, lessons and feedback support single backticks around
inline code, triple-backtick fences on their own lines, and simple math such
as `$x^{12}$`, `$H_2O$` or `\(2 \times 10^3\)`. The browser builds local text
elements. HTML remains literal. Reserve `@probe:` and `@bank:` for the
engine. Reuse an id for wording corrections. Give a different test a new id
to keep its review history distinct.

| Kind | Additional fields | How it works |
|---|---|---|
| `lesson` | `body` | Put a worked example here. Reading carries no grade. |
| `recall` | `answers`, optional `case_sensitive` | A nonempty array of acceptable strings. Unicode NFC and whitespace are normalized. Case is ignored by default. Accents remain meaningful. |
| `fluency` | `answers`, `target_ms`, optional `case_sensitive` | Short timed recall, from 100 to 60,000 milliseconds. Give each drill a `tool` topic. |
| `choice` | `choices` and `answer` | Two or more distinct strings. Specify the correct text. Choices shuffle for each presentation. |
| `number` | `value`, optional `tolerance` and `unit` | Finite numbers. Tolerance is absolute and defaults to zero. Enter the number alone or append the displayed unit exactly. Scientific notation works. Units are never converted. |
| `sequence` | `parts`, optional `separator` | Give pieces in their correct order. They appear shuffled. The terminal accepts a JSON array or joined text. The separator defaults to a space. |
| `self` | `rubric`, optional `sample` | Observable criteria plus an optional model response. Reveal after the attempt. |
| `code` | `exercise` | A full lowercase bank digest or an included problem with its original topic id. |

A topic's `kind` is `fact`, `concept`, `context`, `skill` or `tool`. Set
`gradable` to `false` for a performance only a person can assess. Link the
prerequisite in `from` to the dependent in `to`. Only `requires` blocks study.
`helps` gives helpful background priority when other factors tie. A learner
can still practice the target directly. `encompasses` propagates practice
credit without proving the other topic.

### Fluency drills

In **Build a set**, choose **Fluency drill** for quick responses such as
reading kana, typing a keyboard shortcut by name or recalling a product.
For example, use `{"id":"kana-ne","node":"ne","kind":"fluency","prompt":"ね","answers":["ne"],"target_ms":3000}`.
Budget enough time for the learner to enter the answer on their device.
Use another id for a different time target.

Drills rotate between other prompts until you reach the session limit,
skip the prompt or become fluent. The last five attempts must contain
at least four independent, correct timed answers, including the last one.
Their median response time must meet the target. A fluent drill leaves
the regular queue. You can still choose extra practice and a miss reopens
the drill. Its timing window is separate from spaced review.

The browser measures from presentation through submission, before saving
or network time. A hint, paste, dropped text, pause, hidden tab or restored
prompt blocks timed credit for that attempt. The terminal accepts a measured
duration via `benkyou next kana --answer ne --response-ms 1350`. Omitting
the time records an untimed attempt. Timings are for personal practice.

### Multiple objectives on one topic

By default, questions on the same topic offer alternative practice. To
require several outcomes, list one question id per entry in the topic's
`goals` in a parallel `checkpoints` array. For example, the algorithms starter
uses `["trace-map", "complement", "order"]`. The latest attempt at **each**
must pass independently. More variants can be added without moving this
threshold. A manual whole-topic score applies to all its objectives. A
comprehensive placement pass on a knowledge topic can stand until direct
practice begins. Skills still need a performance.

Each checkpoint must be a distinct graded question on that topic. Lessons,
diagnostic reflections and banked programs cannot be checkpoints. Use
separate topics with a prerequisite link to order steps or require several
programs. On a `requires` edge, `needs_goals: [0, 2]` lets a learner proceed
after just the first and third checks, provided the parent's own
prerequisites hold. Without an explicit mapping, the whole topic is required.

### Extending and sharing

`benkyou export rhythm > copy.json` exports material with a blank assessment.
`benkyou init copy --from copy.json` starts a fresh set. The import discards
another learner's assessment. The export contains the answer keys. It omits
practice history, drafts, notes, workspaces and custom exercise files.

For a self-contained programming course, choose **Export with exercises**
in set settings. Use **New study set → Import JSON** on the other machine
and confirm local validation. The equivalent commands are

```sh
benkyou export algorithms --bundle > practice.bundle.json
benkyou init practice --bundle practice.bundle.json
```

The versioned JSON includes attached exercise sources, fixtures, hidden
checks and reference solutions. Review the file before sharing it. Only
import executable material from a source you trust. A digest identifies
the files and does not establish who wrote them. Benkyou checks the
references and paths and gates **all** exercises locally under isolation
before creating the set. It never imports a pass from another machine.
Use `--container` and optionally `--image REF` to choose the container
runner. Dependency wheels must already be warm for that runner. No package
installation occurs during import. Portable tasks support up to 64
known-bad answers and 900 seconds per step. The browser accepts files up
to 7 MiB and the CLI handles larger transfers.

To append, save this array to `more.json` and run
`benkyou add rhythm --from more.json --preview`.
Omit `--preview` to apply it.

```json
[
  {
    "id": "reverse", "node": "count", "kind": "recall",
    "prompt": "Which note lasts two beats in 4/4?",
    "answers": ["half note", "a half note", "minim", "a minim"]
  }
]
```

You can also supply `{"nodes": [...], "edges": [...], "items": [...]}`.
New links must point to new topics. Existing ids and active prompts are
protected. Finish an active generated probe before replacing it with authored
questions. For additional independent questions, `add GOAL --pairs FILE` works
without ids.

## What counts as progress

The scheduler recomputes availability after each activity. A pass on an
interview probe can establish knowledge. Demonstrating a skill requires a
performance. A direct miss reopens the topic and its dependents until you
recover. Hints, partial scores and indirect credit alone cannot establish
mastery. A `Good` or `Easy` self-rating can establish a human-assessed performance.
A self-rating on a machine-gradable skill is a diagnostic, so a reflection
cannot replace a required program. On such a topic, short warm-ups alongside
a program or timed drill also count as diagnostics. When the performance
itself is a calculation, sequence or other checked response, the built-in
answer key can grade it directly. A separate `practice GOAL NODE SCORE`
command lets you explicitly record work outside a session.

Short answers, choices, sequences, calculations and self-rated questions
have individual review dates. Benkyou uses the [FSRS-5 memory model](https://github.com/open-spaced-repetition/awesome-fsrs/wiki/The-Algorithm#fsrs-5)
with default weights, a 90% retention target and whole UTC days. No random
jitter or personal parameter fitting is applied. Checked passes use Good.
Checked misses and assisted answers use Again. Partial credit uses Hard
with stability capped at its previous value. All three kinds of incomplete
work are due immediately. A clean retry uses the remaining memory estimate.
An early independent success keeps the planned date and the original memory
estimate. On upgrade, existing dates stand and the first new grade uses the
old interval as the starting stability.

An independent pass on a topic can also postpone nearby retrievals on topics
it `encompasses`. Only previously successful items with a review approaching
or due today qualify. The maximum extension is half their original interval
at one hop, a quarter at two, rounded to days and capped at seven days.
Repeated bonuses never stack. Overdue and missed items stay due. This
indirect practice never inserts a grade or changes a memory estimate.

`inventory.due` counts available activities. `inventory.demonstrated` counts
ready topics. A topic can be demonstrated and still have more to practice.

Use **Run** to try visible examples without recording a grade. **Submit**
records the result of a validated checker. **Revise code** keeps your edits
and any hint use. A revision is part of the same timed activity. Later
sessions start with a fresh workspace. A solved program earns no extra
mastery by repeated submission. Fully worked and faded exercises call for
a new, less guided variant. A solved independent problem eventually calls
for a new problem on the same skill. See `inventory.needs_variant` and
`follow_up`. Use `order GOAL --kind exercise --node ID`, validate the new
problem and attach the new digest.

The **Library data lab** starter lets you **Pick a task** or work through
all four in an 18-minute session. Run `benkyou init lab --sample workshop`
and `benkyou study lab` to start from the terminal. The
[source directories](../assets/study/workshop) double as exercise templates.

| Included problem | Topic id | Learner file |
|---|---|---|
| `builtin:pair` | `find_pair` | `solution.py` |
| `builtin:gap` | `longest_gap` | `solution.py` |
| `builtin:sql` | `branch_counts` | `answer.sql`, tested against several SQLite databases |
| `builtin:debug` | `renewals` | `renew.py`, with a visible reproduction and hidden regression checks |
| `builtin:terminal` | `late_titles` | `report.sh`, run by `sh` with different input streams |
| `builtin:artifact` | `loan_policy` | `policy.json`, checked for keys, types and values |

For a custom set, choose **Code challenge** in the builder. Pick an included
problem or a local bank entry. Two programs with the same concept id share
a topic. The editor saves automatically and the download icon saves the current
file to your device. For a task without starter files, create the requested
files in the displayed workspace and choose **Reload files**. Use one editor
at a time to avoid overwriting an external edit.

With no runner available, skip a code activity or return later. Other
available activities remain usable. Check `benkyou runner` for container
status. A custom exercise needs to be gated locally with the same backend,
image and runner semantics as the study session.

## Reviewing recall questions in Anki

Local review works without Anki. To use an existing Anki collection, open
Anki with AnkiConnect enabled. Preview the study set first.

```sh
benkyou anki vocab
benkyou anki vocab --push
benkyou anki vocab --pull
benkyou anki vocab --use-anki
benkyou anki vocab --local
```

| Command option | Effect |
|---|---|
| No option | Offline preview of the deck and every eligible note. |
| `--push` | Add or update authored `recall` questions. Copies the prompt, accepted answers, explanation and course title. Running it again can overwrite Anki-side edits to those fields. |
| `--pull` | Save a private snapshot of queue status and review counts. Refresh **Course health** to see it. |
| `--use-anki` | Pull and hand off matching cards to Anki after an independent answer here. Complete the subsequent reviews in Anki. |
| `--local` | Forget the snapshot and use the local review dates again. Works offline. |

The default deck is `Benkyou::GOAL`. To choose another, supply `--deck NAME`
on both the first push and the first pull or handoff. Benkyou remembers the
deck with the snapshot. Each note's identity uses the deck, goal id and
item id, so you can correct a prompt and push again without creating a new
card. Use distinct decks for separate copies of the same course. Removing
or archiving local material leaves Anki notes alone.

Only the explicit push, pull and handoff commands contact
[AnkiConnect](https://github.com/FooSoft/anki-connect/blob/master/API_LEGACY.md).
The snapshot uses [Anki's queue searches](https://docs.ankiweb.net/manual/searching)
and stays unchanged until you pull again. Refresh it after Anki edits, moves,
suspensions or reviews. A missing, changed, buried or suspended card uses
the local schedule. You can still use Extra practice. A local miss brings
the item back into practice here. No Anki counts or grades unlock topics,
and no Benkyou attempts, hints, submissions or private notes are uploaded.

## Upgrading from 0.6.0

Back up the three files below, then run `benkyou study` with the new
binary. Open an existing set to resume a draft or review your last
session. No conversion command or reimport is needed. Review dates
stay in place until the next grade.

Your saved courses keep their authored content and checkpoint definitions.
For example, an older copy of the Python starter still treats the
three tracing questions as alternatives. To try the new checkpoints
and placement guides alongside your own copy, use a fresh name.

```sh
benkyou init pairs-v2 --sample algorithms
benkyou study
```

From the new set's settings, choose **Placement check** to try the
interview before starting practice.

Use the new binary for future writes. Older versions do not understand
timed drills and can drop new fields when saving a graph or review.

## Storage and recovery

A name resolves under `$XDG_DATA_HOME/benkyou/goals`, usually
`~/.local/share/benkyou/goals`. A path containing `/` or ending in `.json` is
used directly. Back up the following files together.

| File | Contents |
|---|---|
| `NAME.json` | Material, graph, interview state, archived activities and reserved ids. |
| `NAME.fluency.json` | Direct attempts, indirect credit and review dates. |
| `NAME.session.json` | Current turn, draft, results, history, stars, notes and optional Anki snapshot. |

A hidden sibling lock serializes writers. File replacement is atomic. A
pending grade in the session file is replayed on the next session access
after an interruption. If another window changes the session, copy any
unsaved text before reloading. Avoid editing the course by hand during
an active prompt.

The exercise bank lives at `$XDG_DATA_HOME/benkyou/items/DIGEST`. Study
programs stay under `$XDG_STATE_HOME/benkyou/study/SESSION/DIGEST/work`.
The default state root is `~/.local/state`. The older `attempt`, `grade` and
`serve` commands use `benkyou/exercises/CONCEPT/SLUG/work` under that root.
Keep workspaces too if you want to preserve source code. Dependency caches
under `$XDG_CACHE_HOME/benkyou` can be rebuilt.

All progress is local. Files are plain text. Keep the tokenized study URL
private. When sharing a course, use **Export course** and inspect the output.
Neither a notebook nor a study session is a place to store secrets.

## Testing the interface

The browser test uses a temporary learner directory. It covers placement,
resume, composed input, stale tabs, delayed saves, editing, restore, drills,
deadlines, notebook search, downloads, a simulated Anki handoff and all
four starter sessions. The code path includes a new banked exercise with
an empty workspace, a bundle transfer and the fixed-queue editor.
A browser, Node and `playwright-core` are development-only dependencies.

```sh
cargo build --locked
tools_dir="$(mktemp -d)"
npm install --prefix "$tools_dir" --no-save --ignore-scripts playwright-core@1.66.0
node "$tools_dir/node_modules/playwright-core/cli.js" install --only-shell chromium
NODE_PATH="$tools_dir/node_modules" \
  BENKYOU_BROWSER_CODE=1 node tests/study_browser.cjs
```

CI runs the full suite with its runner image pulled. Locally you can use
bubblewrap or run `target/debug/benkyou runner --pull` first. Set `CHROMIUM`
to use an existing browser instead of installing one. Omit
`BENKYOU_BROWSER_CODE` to skip code execution. Use `BENKYOU_BIN` for a
different binary and `BENKYOU_SCREENSHOTS` for an existing output directory.
