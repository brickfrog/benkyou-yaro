// Headless end-to-end checks. Run against the built CLI with
// playwright-core on NODE_PATH. All learner data lives under one temp dir.
"use strict";
const { chromium } = require("playwright-core");
const { spawn, execFileSync } = require("node:child_process");
const { once } = require("node:events");
const { createServer } = require("node:http");
const fs = require("node:fs");
const path = require("node:path");
const os = require("node:os");
const assert = require("node:assert/strict");
const base = fs.mkdtempSync(path.join(os.tmpdir(), "benkyou-ui-"));
const env = {
  ...process.env,
  XDG_DATA_HOME: base + "/data",
  XDG_STATE_HOME: base + "/state",
  XDG_CACHE_HOME: base + "/cache",
  TMPDIR: base,
};
const bin = process.env.BENKYOU_BIN || path.resolve("target/debug/benkyou");
const cli = (...args) =>
  JSON.parse(execFileSync(bin, args, { env, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }));
const screenshot = async (p, name) => {
  if (process.env.BENKYOU_SCREENSHOTS)
    await p.screenshot({
      path: path.join(process.env.BENKYOU_SCREENSHOTS, name + ".png"),
      fullPage: true,
    });
};
const click = (p, name) => p.getByRole("button", { name, exact: true }).click();
const ready = (p, selector) => p.locator(selector).first().waitFor({ state: "visible" });
const ensureFits = async (p) =>
  assert(
    await p.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth),
    "page overflows at " + p.viewportSize().width
  );
const saved = (p) =>
  p.waitForFunction(() => document.querySelector("#save-status")?.textContent === "Saved");
const action = async (p, op, fn) => {
  const after = p.waitForResponse(
    (r) => r.url().includes("/api/study?") && r.request().postDataJSON()?.action === op
  );
  const [res] = await Promise.all([after, fn()]);
  const data = await res.json();
  assert.equal(res.status(), 200, JSON.stringify(data));
  await p.locator("#app[aria-busy=true]").waitFor({ state: "hidden" });
  return data;
};
const press = (p, op, label) => action(p, op, () => click(p, label));

async function drafts(p, browser) {
  await click(p, "New study set");
  await p.getByLabel("Set name").fill("Music & art");
  await p
    .getByLabel("Questions and answers")
    .fill("First draft :: car\nWho painted Guernica? :: Picasso");
  await click(p, "Create & study");
  await p.locator("#answer, .form-error:not([hidden]), #notice:not([hidden])").first().waitFor();
  if (!(await p.isVisible("#answer")))
    throw new Error(
      await p.locator(".form-error:not([hidden]), #notice:not([hidden])").first().textContent()
    );
  await ready(p, "#answer");
  let release, sent;
  const blocked = new Promise((done) => {
    release = done;
  });
  const holding = new Promise((done, fail) => {
    sent = done;
    setTimeout(() => fail(new Error("no autosave")), 5000).unref();
  });
  const writes = [];
  await p.route("**/api/study?*", async (route) => {
    const body = route.request().postDataJSON();
    if (body.action === "save" && body.edits.draft) {
      writes.push(body.edits.draft);
      if (writes.length === 1) {
        sent();
        await blocked;
      }
    }
    await route.continue();
  });
  await p.fill("#answer", "cat");
  await holding;
  await p.fill("#answer", "car");
  await p.fill("#note", "Changed one letter.");
  await click(p, "Star for review");
  release();
  await saved(p);
  assert.deepEqual(writes, ["cat", "car"]);
  const result = cli("next", "music-art");
  assert.equal(result.draft, "car");
  assert.equal(result.note, "Changed one letter.");
  assert(result.starred);
  await p.reload();
  await ready(p, "#answer");
  assert.equal(await p.inputValue("#answer"), "car");
  await click(p, "Pause session");
  await click(p, "Resume");
  await p.locator("#answer").focus();
  await p.locator("#answer").dispatchEvent("compositionstart");
  await p.keyboard.press("Enter");
  await p.locator("#answer").dispatchEvent("compositionend");
  assert(await p.isVisible("#answer"));
  const other = await browser.newPage();
  other.setDefaultTimeout(6000);
  await other.goto(p.url());
  await ready(other, "#answer");
  const answer = await press(p, "answer", "Check answer");
  assert.equal(answer.credit.score, 1);
  await press(p, "continue", "Continue");
  await other.fill("#answer", "must not land on the next prompt");
  await ready(other, "#notice");
  assert.match(await other.innerText("#notice"), /changed in another/);
  await other.close();
  assert.equal(cli("next", "music-art").draft, "");
  await p.fill("#answer", "Picasso");
  await p.keyboard.press("Enter");
  await ready(p, ".feedback");
  await press(p, "continue", "Continue");
  await ready(p, ".recap");
  await click(p, "Topics & progress");
  await ready(p, ".topic-entry");
  assert.equal(await p.locator(".topic-entry").count(), 2);
  assert.equal(await p.locator(".recent").count(), 1);
  await ensureFits(p);
  await screenshot(p, "topics");
  await click(p, "View activities");
  assert.equal(await p.locator(".history-items .result-row").count(), 2);
  assert(!(await p.innerText(".history-items")).includes("Picasso"));
  await click(p, "Close");
  const focused = await press(p, "new", "Practice Who painted Guernica?");
  assert.equal(focused.options.topic, "q2");
  assert.equal(focused.prompt.id, "q2");
  await p.fill("#answer", "Picasso");
  await press(p, "answer", "Check answer");
  const recap = await press(p, "continue", "Continue");
  assert.equal(recap.summary.activities, 1);
  await click(p, "Plan more practice");
  const download = p.waitForEvent("download");
  await click(p, "Download JSON");
  const brief = JSON.parse(fs.readFileSync(await (await download).path(), "utf8"));
  assert.equal(brief.order, "study");
  assert.equal(brief.context.existing_material[0].prompt, "Who painted Guernica?");
  assert(!JSON.stringify(brief).includes("Picasso"));
  assert(!JSON.stringify(brief).includes("Changed one letter"));
  await click(p, "Close");
  await click(p, "Open notebook");
  await ready(p, ".note-row");
  assert.match(await p.innerText(".note-row"), /Changed one letter/);
  await p.getByLabel("Search notebook").fill("nothing matches");
  assert(!(await p.isVisible(".note-row")));
  await p.getByLabel("Search notebook").fill("ONE LeTTeR");
  await ready(p, ".note-row");
  await screenshot(p, "notebook");
  const notes = p.waitForEvent("download");
  await click(p, "Download notes for Music & art");
  const text = fs.readFileSync(await (await notes).path(), "utf8");
  assert.match(text, /★ First draft\nChanged one letter\./);
  assert(!text.includes("Picasso"));
  await click(p, "Study sets");
  await ready(p, ".starter");
  console.log("PASS latest edit, autosave, pause, resume, IME, notebook, stale tab, brief");
}

async function noteFiles(p) {
  await click(p, "New study set");
  await p.getByLabel("Load notes from a file").setInputFiles({
    name: "Chinese.csv",
    mimeType: "text/csv",
    buffer: Buffer.from('Front,Back\n"Which drink, 茶?",tea\n"水",water'),
  });
  await ready(p, ".text-preview");
  assert.equal(await p.getByLabel("Set name").inputValue(), "Chinese");
  assert.match(await p.innerText(".text-preview"), /2 questions.*茶.*tea.*water/s);
  await ensureFits(p);
  await screenshot(p, "import");
  await p.getByLabel("Questions and answers").fill("Q: No answer");
  await click(p, "Preview questions");
  await ready(p, ".form-error:not([hidden])");
  assert.match(await p.innerText(".form-error"), /line 1/);
  await p.getByLabel("Text format").selectOption("markdown");
  await p.getByLabel("Questions and answers").fill("{{c1::茶}} means {{c2::tea}}");
  await click(p, "Preview questions");
  await ready(p, ".text-preview");
  await click(p, "Create & study");
  await ready(p, "#answer");
  assert.equal(await p.innerText(".prompt"), "[…] means tea");
  assert.equal(cli("overview", "chinese").inventory.activities, 2);
  await p.locator(".text-preview").waitFor({ state: "detached" });
  await p.fill("#answer", "茶");
  const res = await press(p, "answer", "Check answer");
  assert.equal(res.credit.score, 1);
  await press(p, "continue", "Continue");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS UTF-8 file import, preview validation and grouped cloze");
}

async function importDrills(p) {
  await click(p, "New study set");
  await p.getByLabel("Set name").fill("Symbols");
  await p.getByLabel("Questions and answers").fill("Cobalt :: Co\nPotassium :: K");
  await p.getByText("Answer matching & timing", { exact: true }).click();
  await p.getByLabel("Practice type").selectOption("fluency");
  await p.getByLabel("Answer matching").selectOption("exact");
  await p.getByLabel("Target time").fill("0");
  await click(p, "Preview questions");
  await ready(p, ".form-error:not([hidden])");
  await p.getByLabel("Target time").fill("3000");
  await click(p, "Preview questions");
  await ready(p, ".text-preview");
  assert.match(
    await p.innerText(".text-preview"),
    /2 questions.*Fluency drills.*3 s.*Match capitalization/s
  );
  await ensureFits(p);
  await screenshot(p, "import-drills");
  await click(p, "Create & study");
  await ready(p, "#drill-status[data-start]");
  await p.fill("#answer", "CO");
  const result = await press(p, "answer", "Check answer");
  assert.equal(result.credit.score, 0);
  assert.equal(result.credit.drill.target_ms, 3000);
  assert.equal(result.credit.drill.timed_correct, 0);
  await press(p, "continue", "Continue");
  assert.equal(await p.innerText(".prompt"), "Potassium");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS timed table import, preview, strict case and drill rotation");
}

async function drills(p) {
  await click(p, "New study set");
  await click(p, "Build a set");
  await p.getByLabel("Set name").fill("Fast kana");
  await p.getByLabel("Question type").selectOption("fluency");
  await p.getByLabel("Prompt", { exact: true }).fill("Read ね in romaji");
  await p.getByLabel("Accepted answers").fill("ne");
  await p.getByLabel("Target time").fill("60000");
  await click(p, "Create & study");
  await ready(p, "#drill-status[data-start]");
  await ensureFits(p);
  await screenshot(p, "drill");
  await click(p, "Pause session");
  await click(p, "Resume");
  await ready(p, "#drill-status:not([data-start])");
  await p.fill("#answer", "ne");
  let mark = await press(p, "answer", "Check answer");
  assert.equal(mark.credit.drill.response_ms, null);
  await press(p, "continue", "Continue");
  await ready(p, "#drill-status[data-start]");
  await p.fill("#answer", "ne");
  await saved(p);
  await p.reload();
  await ready(p, "#drill-status:not([data-start])");
  assert.equal(await p.inputValue("#answer"), "ne");
  mark = await press(p, "answer", "Check answer");
  assert.equal(mark.credit.drill.response_ms, null);
  await press(p, "continue", "Continue");
  await p.locator("#answer").dispatchEvent("paste");
  await p.fill("#answer", "ne");
  mark = await press(p, "answer", "Check answer");
  assert.equal(mark.credit.drill.response_ms, null);
  for (let i = 1; i <= 4; i++) {
    await press(p, "continue", "Continue");
    await ready(p, "#drill-status[data-start]");
    await p.fill("#answer", "ne");
    const input = p.locator("#answer");
    await input.dispatchEvent("compositionstart");
    await input.press("Enter");
    await input.dispatchEvent("compositionend");
    assert(await p.isVisible("#answer"));
    mark = await action(p, "answer", () => input.press("Enter"));
    assert(mark.credit.drill.response_ms > 0);
    assert.equal(mark.credit.drill.timed_correct, i);
    assert.equal(mark.credit.demonstrated, i === 4);
  }
  assert.match(await p.innerText(".feedback"), /Retired from regular practice/);
  const done = await press(p, "continue", "Continue");
  assert.equal(done.phase, "summary");
  assert.equal(done.inventory.due, 0);
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS timed drills, pause, paste, reload, composition, accuracy and retirement");
}

async function pickTask(p) {
  if (!(await p.locator(".starter").first().isVisible()))
    await p.locator(".samples summary").first().click();
  await click(p, "Pick a task in Library data lab");
  const start = await press(p, "open", "Overdue titles");
  assert.equal(start.options.topic, "late_titles");
  assert.equal(start.prompt.kind, "lesson");
  assert.equal(start.prompt.id, "stream-example");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS focus on one independent workshop task");
}

async function build(p) {
  await click(p, "New study set");
  await click(p, "Build a set");
  await p.getByLabel("Set name").fill("Live builder");
  await p.getByLabel("Question type").selectOption("number");
  await p.getByLabel("Prompt", { exact: true }).fill("How many sides does a hexagon have?");
  await p.getByLabel("Expected value").fill("6");
  await click(p, "Add question");
  await p.getByLabel("Question type").last().selectOption("self");
  await p.getByLabel("Prompt", { exact: true }).last().fill("Draw a hexagon.");
  await p.getByLabel("How to assess").fill("Six straight sides\nClosed shape");
  await screenshot(p, "builder");
  await click(p, "Create & study");
  await p.locator("#answer, .form-error:not([hidden]), #notice:not([hidden])").first().waitFor();
  if (!(await p.isVisible("#answer")))
    throw new Error(
      await p.locator(".form-error:not([hidden]), #notice:not([hidden])").first().textContent()
    );
  await ready(p, "#answer");
  await p.fill("#answer", "nan");
  await click(p, "Check answer");
  await ready(p, "#notice");
  assert.match(await p.innerText("#notice"), /finite number/);
  assert.equal(cli("next", "live-builder").summary.activities, 0);
  await p.fill("#answer", "6");
  await press(p, "answer", "Check answer");
  await press(p, "continue", "Continue");
  await p.fill("#answer", "Sketched on paper.");
  await press(p, "answer", "Compare with rubric");
  await ready(p, ".ratings");
  await press(p, "rate", "Good");
  const end = await press(p, "continue", "Continue");
  assert.equal(end.summary.correct, 1);
  assert.equal(end.summary.self_rated, 1);
  await click(p, "All sets");
  await ready(p, ".starter");
  await click(p, "Manage Live builder");
  const download = p.waitForEvent("download");
  await click(p, "Export course");
  const exported = JSON.parse(fs.readFileSync(await (await download).path(), "utf8"));
  assert.equal(exported.items.length, 2);
  assert.deepEqual(exported.state.known, []);
  assert(!exported.notebook);
  await click(p, "Add activities");
  await p.getByLabel("Questions and answers").fill("What comes after 42? :: 43");
  await click(p, "Add activities");
  await p.locator("dialog").waitFor({ state: "hidden" });
  await p.getByText(/1 available · 3 activities/).waitFor();
  await click(p, "Study Live builder");
  await ready(p, "#answer");
  assert.match(await p.locator(".prompt").innerText(), /after 42/);
  await click(p, "All sets");
  await ready(p, ".starter");
  console.log("PASS builder, number, rubric, clean export, add and continue");
}

async function mixedBuilder(p) {
  await p.setViewportSize({ width: 390, height: 844 });
  await click(p, "New study set");
  await click(p, "Build a set");
  await p.getByLabel("Set name").fill("Symbols and sentences");
  await p.getByLabel("Prompt", { exact: true }).fill("What is the chemical symbol for cobalt?");
  await p.getByLabel("Accepted answers").fill("Co");
  await p.getByLabel("Answer matching").selectOption("exact");
  await click(p, "Add question");
  await p.getByLabel("Question type").last().selectOption("sequence");
  await p.getByLabel("Prompt", { exact: true }).last().fill("Build the word for Chinese language.");
  await p.getByLabel("Pieces in the right order").fill("中\n文");
  await p.getByLabel("Join pieces with").selectOption("none");
  await ensureFits(p);
  await click(p, "Create & study");
  await ready(p, "#answer");
  await p.fill("#answer", "CO");
  const failed = await press(p, "answer", "Check answer");
  assert.equal(failed.credit.score, 0);
  const next = await press(p, "continue", "Continue");
  assert.deepEqual(next.prompt.parts, ["文", "中"]);
  await click(p, "中");
  await click(p, "文");
  const checked = await press(p, "answer", "Check answer");
  assert.equal(checked.prompt.answer_key, "中文");
  assert.equal(checked.credit.score, 1);
  await press(p, "continue", "Continue");
  await p.fill("#answer", "Co");
  await press(p, "answer", "Check answer");
  const recap = await press(p, "continue", "Continue");
  assert.deepEqual(recap.revisit, []);
  await click(p, "Topics & progress");
  await ready(p, ".topic-entry");
  await ensureFits(p);
  await screenshot(p, "mobileTopics");
  await click(p, "View activities");
  await ensureFits(p);
  assert.equal(await p.locator(".history-items .result-row").count(), 3);
  const review = await action(p, "new", () =>
    p
      .locator("dialog")
      .getByRole("button", { name: /Practice What is the chemical symbol/ })
      .first()
      .click()
  );
  assert.equal(review.options.topic, "topic-1");
  await click(p, "Finish");
  await press(p, "finish", "Finish session");
  await click(p, "All sets");
  await ready(p, ".starter");
  console.log("PASS mobile builder, case sensitivity, Chinese spacing, retry, progress");
}

async function editorKeys(code) {
  const starter = await code.inputValue();
  await code.fill("if x:");
  await code.press("End");
  await code.press("Enter");
  assert.equal(await code.inputValue(), "if x:\n    ");
  await code.press("Tab");
  assert.equal(await code.inputValue(), "if x:\n        ");
  await code.fill("first\nsecond\n");
  await code.selectText();
  await code.press("Tab");
  assert.equal(await code.inputValue(), "    first\n    second\n");
  await code.press("Shift+Tab");
  assert.equal(await code.inputValue(), "first\nsecond\n");
  await code.dispatchEvent("keydown", { key: "Tab", isComposing: true });
  assert.equal(await code.inputValue(), "first\nsecond\n");
  await code.fill(starter);
}

async function sample(p, name) {
  const course = cli("schema", "--study", "--sample", name);
  const lab = {
    sql: [
      "answer.sql",
      "SELECT b.name, COUNT(l.id) FROM branches b LEFT JOIN loans l ON l.branch=b.name AND l.returned=0 GROUP BY b.name ORDER BY b.name",
    ],
    debug: [
      "renew.py",
      "def renew(due_day, today, holds):\n    if holds or today > due_day: return None\n    return due_day + 14\n",
    ],
    terminal: ["report.sh", "grep '^late\t' | cut -f2 | LC_ALL=C sort -u\n"],
    artifact: [
      "policy.json",
      JSON.stringify({ loan_days: 21, renewal_limit: 2, email_enabled: true, reminder_days: [7, 1] }),
    ],
  };
  if (name === "mandarin") await p.setViewportSize({ width: 390, height: 844 });
  else await p.setViewportSize({ width: 1320, height: 860 });
  await ensureFits(p);
  let state = await press(p, "open", "Start " + course.goal.target);
  let revised = false;
  for (let n = 0; n < 60 && state.phase !== "summary"; n++) {
    const { prompt: q, phase } = state;
    const data = course.items.find((i) => i.id === q.id);
    assert(data);
    await ensureFits(p);
    if (phase === "feedback") {
      if (q.kind === "code" && state.credit.score < 1 && !revised) {
        revised = true;
        state = await press(p, "retry", "Revise code");
        continue;
      }
      assert.equal(state.credit.score, 1, JSON.stringify(state));
      state = await press(p, "continue", "Continue");
    } else if (phase === "rating") {
      state = await press(p, "rate", "Good");
    } else if (q.kind === "lesson") {
      state = await press(p, "continue", "Continue");
    } else if (q.kind === "code") {
      assert(q.code, q.unavailable);
      if (lab[q.id]) await click(p, lab[q.id][0]);
      const starter = await p.inputValue("#editor");
      await screenshot(p, "code");
      await p.setViewportSize({ width: 375, height: 780 });
      await ensureFits(p);
      await p.setViewportSize({ width: 1320, height: 860 });
      if (!revised) {
        await editorKeys(p.locator("#editor"));
        const run = await press(p, "run", "Run");
        assert.equal(run.output.exit, 0);
        assert.equal(run.credit, null);
        state = await press(p, "submit", "Submit");
        assert.equal(state.output.verdict, "Fail");
        continue;
      }
      assert(starter.length > 0);
      const code = lab[q.id]
        ? lab[q.id][1]
        : q.id === "pair"
          ? "def pair_sum(values, target):\n    seen = {}\n    for i, x in enumerate(values):\n        if target-x in seen: return seen[target-x], i\n        seen.setdefault(x, i)\n"
          : "def longest_gap(readings):\n    return max((i-readings.index(v) for i, v in enumerate(readings)), default=0)\n";
      await p.fill("#editor", code);
      const download = p.waitForEvent("download");
      await click(p, "Download current file");
      assert.equal(fs.readFileSync(await (await download).path(), "utf8"), code);
      state = await press(p, "submit", "Submit");
      assert.equal(state.output.verdict, "Pass");
    } else {
      if (q.kind === "sequence") {
        await screenshot(p, "sequence");
        for (const value of data.parts)
          await p.locator(".pieces").getByRole("button", { name: value, exact: true }).first().click();
      } else if (q.kind === "choice") {
        await p.locator(".option-copy").getByText(data.answer, { exact: true }).click();
      } else {
        const text =
          q.kind === "self" ? "My answer" : q.kind === "number" ? String(data.value) : data.answers[0];
        await p.fill("#answer", text);
      }
      state = await press(p, "answer", q.kind === "self" ? "Compare with rubric" : "Check answer");
    }
  }
  assert.equal(state.phase, "summary");
  assert.equal(state.inventory.demonstrated, 4);
  if (name === "algorithms") {
    assert.equal(state.summary.activities, 7);
    assert.equal(state.summary.revisions, 1);
    assert.equal(state.summary.estimated, 1175);
  }
  await ensureFits(p);
  await screenshot(p, name + "-summary");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  await ensureFits(p);
  if (!(await p.locator(".starter").first().isVisible())) await p.locator(".samples summary").click();
  console.log("PASS browser course", name, state.summary.activities, "activities");
}

// A task can extend an existing topic without a starter file. Its check
// writes to work/ on purpose. Only the copy being graded should change.
async function externalEditor(p) {
  const task = path.join(base, "blank");
  for (const folder of ["setup", "solution", "check"])
    fs.mkdirSync(path.join(task, folder), { recursive: true });
  const prompt = "Which indices in [3, 7, 1] sum to 10? Write them in answer.txt.";
  fs.writeFileSync(
    path.join(task, "instruction.md"),
    prompt + " Use zero-based indices separated by a space.\n"
  );
  fs.writeFileSync(
    path.join(task, "task.toml"),
    `schema_version = "1"
[task]
id = "pair-trace"
concept_id = "find_pair"
kind = "artifact"
guidance_level = "blank"
[limits]
setup_secs = 10
learner_secs = 10
check_secs = 10
[verify]
cmd = "sh check/grade.sh"
must_pass = ["correctness"]
hidden = false
[[known_bad]]
id = "one-based"
trap = "Indexing from one"
files."answer.txt" = "1 2"
`
  );
  fs.writeFileSync(path.join(task, "solution/solve.sh"), "echo '0 1' > answer.txt\n");
  fs.writeFileSync(
    path.join(task, "check/grade.sh"),
    `score=0
if [ -f work/answer.txt ] && grep -qx '0 1' work/answer.txt; then score=1; fi
printf '{"correctness":%s}' "$score" > out/reward.json
echo changed > work/answer.txt
`
  );
  const digest = cli("gate", task).banked.digest;
  const course = cli("schema", "--study", "--sample", "algorithms");
  await click(p, "Manage " + course.goal.target);
  await click(p, "Add activities");
  await click(p, "Build a set");
  await p.getByLabel("Question type").selectOption("code");
  const select = p.getByLabel("Choose a problem");
  await select.selectOption("builtin:pair");
  assert.equal(
    await p.getByLabel("Prompt", { exact: true }).inputValue(),
    course.items.find((q) => q.id === "pair").prompt
  );
  assert.equal(await select.locator('optgroup[label="Included problems"] option').count(), 6);
  assert.equal(await select.locator('optgroup[label="Your exercise bank"] option').count(), 1);
  await select.selectOption("manual");
  assert(await p.getByLabel("Full exercise digest").isVisible());
  await select.selectOption(digest);
  assert(!(await p.getByLabel("Full exercise digest").isVisible()));
  await p.getByLabel("Prompt", { exact: true }).fill(prompt);
  await p.setViewportSize({ width: 320, height: 750 });
  await ensureFits(p);
  assert(await p.locator("dialog").evaluate((d) => d.scrollWidth <= d.clientWidth));
  await screenshot(p, "problemPicker");
  await p.setViewportSize({ width: 1320, height: 860 });
  await click(p, "Add activities");
  await p.locator("dialog").waitFor({ state: "hidden" });
  await p.getByText(/1 available · 8 activities/).waitFor();
  const current = await press(p, "new", "Study " + course.goal.target);
  assert.equal(current.inventory.topics, 4);
  assert(current.prompt.code, current.prompt.unavailable);
  await ready(p, ".external-editor");
  assert.equal(await p.locator("#editor").count(), 0);
  const work = current.prompt.code.workspace;
  assert(work.startsWith(base + path.sep));
  const answer = path.join(work, "answer.txt");
  fs.writeFileSync(answer, "0 1\n");
  await press(p, "save", "Reload files");
  await ready(p, "#editor");
  assert.equal(await p.inputValue("#editor"), "0 1\n");
  const result = await press(p, "submit", "Submit");
  assert.equal(result.output.verdict, "Pass");
  assert.equal(fs.readFileSync(answer, "utf8"), "0 1\n");
  await press(p, "continue", "Continue");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS add to an existing skill, external editor, isolated checker");
}

async function portable(p) {
  const course = cli("schema", "--study", "--sample", "algorithms");
  await click(p, "Manage " + course.goal.target);
  const download = p.waitForEvent("download");
  await click(p, "Export with exercises");
  const file = await download;
  assert.match(file.suggestedFilename(), /\.bundle\.json$/);
  const bundle = JSON.parse(fs.readFileSync(await file.path(), "utf8"));
  assert.equal(bundle.exercises.length, 3);
  assert.equal(bundle.course.state.evidence.length, 0);
  bundle.course.goal.id = "portable";
  bundle.course.goal.target = "Transferred course";
  await click(p, "Close");
  await click(p, "New study set");
  await click(p, "Import JSON");
  await p.getByLabel("Course file").setInputFiles({
    name: "practice.bundle.json",
    mimeType: "application/json",
    buffer: Buffer.from(JSON.stringify(bundle)),
  });
  await ready(p, ".bundle-warning");
  await click(p, "Create & study");
  await ready(p, ".form-error:not([hidden])");
  assert.match(await p.innerText(".form-error"), /Confirm local/);
  await p.getByLabel("Validate bundled exercises").check();
  const start = await press(p, "open", "Create & study");
  assert.equal(start.target, "Transferred course");
  assert.equal(start.inventory.demonstrated, 0);
  assert.equal(start.inventory.activities, 8);
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS explicit portable import and local revalidation of all attached exercises");
}

// The original fixed-queue editor has a separate save path. Exercise it
// with two real programs that both contain a file named solution.py.
async function fixedQueue(browser) {
  const dirs = ["pair", "gap"].map((name) => {
    const dir = path.join(base, name);
    fs.cpSync(path.join(__dirname, "../assets/study/algorithms", name), dir, { recursive: true });
    cli("gate", dir);
    return dir;
  });
  const server = spawn(bin, ["serve", ...dirs, "--no-open"], { env });
  const p = await browser.newPage();
  try {
    const [data] = await once(server.stdout, "data");
    const url = new URL(String(data).trim());
    p.setDefaultTimeout(30000);
    const external = [],
      errors = [];
    p.on("pageerror", (error) => errors.push(error.message));
    await p.route("**/*", (route) => {
      const request = new URL(route.request().url());
      if (request.origin === url.origin) return route.continue();
      external.push(request.href);
      return route.abort();
    });
    await p.goto(url.href);
    await p.waitForFunction(() => document.querySelector("#count").textContent === "item 1 of 2");
    const code = p.locator("textarea.ta:visible");
    await code.waitFor();
    await editorKeys(code);
    await code.press("Control+s");
    await p.click("#submit");
    await ready(p, "#next");
    const first = path.join(env.XDG_STATE_HOME, "benkyou/exercises/find_pair/pair/work/solution.py");
    const second = path.join(env.XDG_STATE_HOME, "benkyou/exercises/longest_gap/gap/work/solution.py");
    let unblock;
    const hold = new Promise((r) => {
      unblock = r;
    });
    const messages = [];
    await p.route("**/api/file", async (route) => {
      messages.push(route.request().postDataJSON());
      if (messages.length === 1) await hold;
      await route.continue();
    });
    await Promise.all([
      p.waitForRequest((r) => r.url().endsWith("/api/file")),
      code.fill("# first edit"),
    ]);
    await code.fill("# latest edit");
    await p.click("#next");
    unblock();
    await p.waitForFunction(() => document.querySelector("#count").textContent === "item 2 of 2");
    assert.equal(fs.readFileSync(first, "utf8"), "# latest edit");
    assert.deepEqual(
      messages.map((m) => [m.i, m.content]),
      [
        [0, "# first edit"],
        [0, "# latest edit"],
      ]
    );
    const stale = await p.request.put(url.origin + "/api/file", {
      headers: { "X-Benkyou-Token": url.searchParams.get("t") },
      data: { i: 0, path: "solution.py", content: "stale" },
    });
    assert(!stale.ok());
    assert.match(await stale.text(), /no longer active/);
    assert.equal(fs.readFileSync(second, "utf8"), await code.inputValue());
    await p.click("#submit");
    await ready(p, "#finish");
    await code.fill("# saved at finish");
    await p.click("#finish");
    await ready(p, "#closed");
    assert.equal(fs.readFileSync(second, "utf8"), "# saved at finish");
    assert.deepEqual(errors, []);
    assert.deepEqual(external, []);
    console.log("PASS offline fixed queue, editing, delayed save, Next, stale index, Finish");
  } finally {
    await p.close();
    if (server.exitCode == null) server.kill();
  }
}

async function formatting(p) {
  const course = cli("schema", "--study", "--sample", "mandarin");
  course.goal.target = "Safe text";
  course.nodes = [course.nodes[0]];
  course.edges = [];
  course.items = course.items.slice(0, 3);
  course.items[0].body =
    "Use `<img src=x>` and $x^{12}$ in $H_2O$.\n\n```js\n<script>alert(1)</script>\n\n  indented\n```";
  course.items[1].prompt = "Recall `coffee` <img src=x>";
  course.items[1].answers = ["kāfēi"];
  const input = path.join(base, "rich.json");
  fs.writeFileSync(input, JSON.stringify(course));
  cli("init", "rich", "--from", input);
  await p.reload();
  await p.setViewportSize({ width: 320, height: 740 });
  await press(p, "new", "Start Safe text");
  assert.equal(await p.locator(".lesson-body img, .lesson-body script").count(), 0);
  assert.equal(await p.textContent(".lesson-body sup"), "12");
  assert.equal(await p.textContent(".lesson-body sub"), "2");
  assert.equal(await p.textContent(".lesson-body .inline-code"), "<img src=x>");
  assert.equal(
    await p.textContent(".lesson-body .code-block"),
    "<script>alert(1)</script>\n\n  indented"
  );
  await ensureFits(p);
  await screenshot(p, "format");
  await press(p, "continue", "Continue");
  assert.equal(await p.textContent(".prompt code"), "coffee");
  await p.fill("#answer", "kafei");
  const warned = await press(p, "answer", "Check answer");
  assert(warned.prompt.spelling_check && !warned.credit);
  await p.reload();
  await ready(p, ".spelling");
  assert.equal(await p.inputValue("#answer"), "kafei");
  assert(!(await p.innerText("#app")).includes("kāfēi"));
  await p.fill("#answer", "kāfēi");
  const result = await press(p, "answer", "Check answer");
  assert.equal(result.credit.score, 1);
  assert.equal(result.credit.demonstrated, false);
  await click(p, "Finish");
  await press(p, "finish", "Finish session");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS safe code and math formatting, one spelling check, checkpoints");
}

async function management(p) {
  const file = path.join(base, "editing.txt");
  fs.writeFileSync(file, "First typo :: one\nSecond :: two\nThird :: three");
  cli("init", "edits", "--pairs", file, "--title", "Corrections");
  cli("next", "edits", "--size", "1");
  cli("next", "edits", "--answer", "one", "--note", "Private note");
  const original = cli("next", "edits", "--continue");
  const progress = path.join(env.XDG_DATA_HOME, "benkyou/goals/edits.fluency.json");
  const before = fs.readFileSync(progress, "utf8");
  await p.reload();
  const editor = async (name) => {
    await click(p, "Manage " + name);
    await click(p, "Edit set");
    await ready(p, ".settings-card");
  };
  await editor("Corrections");
  await click(p, "Edit First typo");
  await p.getByLabel("Prompt", { exact: true }).fill("A correction");
  await p.getByLabel("Accepted answers").fill("one\n1");
  await click(p, "Save activity");
  await ready(p, ".item-tools");
  await p.getByRole("button", { name: "Edit A correction" }).waitFor();
  assert.equal(cli("notes", "edits")[0].prompt, "A correction");
  assert.deepEqual(cli("export", "edits").items[0].answers, ["one", "1"]);
  assert.equal(cli("export", "edits").nodes[0].probe, "A correction");
  assert.equal(fs.readFileSync(progress, "utf8"), before);
  await click(p, "Archive A correction");
  await ready(p, ".shelf");
  assert.equal(cli("notes", "edits")[0].archived, true);
  assert.equal(cli("overview", "edits").inventory.activities, 2);
  assert(!JSON.stringify(cli("export", "edits")).includes("A correction"));
  await p.click(".shelf summary");
  await click(p, "Restore A correction");
  await p.getByRole("button", { name: "Edit A correction" }).waitFor();
  await click(p, "Delete Third");
  await click(p, "Delete permanently");
  await p.getByRole("button", { name: "Edit Third" }).waitFor({ state: "detached" });
  await click(p, "Edit details");
  await p.getByLabel("Set name", { exact: true }).fill("Renamed");
  await p.getByLabel("Target date").fill("2027-05-01");
  await click(p, "Save details");
  await p.getByRole("heading", { name: "Renamed" }).waitFor();
  assert.equal(cli("export", "edits").goal.deadline, "2027-05-01");
  await ensureFits(p);
  await screenshot(p, "editing");
  await click(p, "Archive set");
  await p.click(".archive-group summary");
  await click(p, "Manage Renamed");
  await click(p, "Restore set");
  await editor("Renamed");
  await click(p, "Delete set");
  await p.getByLabel("Set name to confirm").fill("Renamed");
  await click(p, "Move to Trash");
  await p.getByRole("button", { name: "Local Trash" }).waitFor();
  assert(!fs.existsSync(progress));
  cli("init", "edits", "--pairs", file, "--title", "A different set");
  await click(p, "Local Trash");
  await click(p, "Restore Renamed");
  await p.getByRole("button", { name: "Manage Renamed" }).waitFor();
  const restored = cli("goals").goals.find((g) => g.target === "Renamed").name;
  assert.notEqual(restored, "edits");
  assert.equal(cli("overview", "edits").target, "A different set");
  assert.equal(cli("overview", restored).inventory.activities, 2);
  assert.equal(cli("overview", restored).inventory.next_due, original.inventory.next_due);
  assert.equal(cli("notes", restored)[0].note, "Private note");
  assert.equal(cli("topics", restored).sessions, 1);
  console.log("PASS edit, archive, delete, restore with a name conflict, preserve notes and reviews");
}

async function placementClues(p) {
  // An imported course or an older copy can name the answers in the topic title.
  const course = cli("schema", "--study", "--sample", "mandarin");
  course.goal.target = "Menu vocabulary";
  const drinks = course.nodes.find((n) => n.id === "drinks");
  assert.doesNotMatch(drinks.title, /\b(?:tea|coffee)\b/i);
  drinks.title = "Tea and coffee";
  const file = path.join(base, "menu.json");
  fs.writeFileSync(file, JSON.stringify(course));
  cli("init", "menu", "--from", file);
  cli("record", "menu", "cups", "fail");
  await p.reload();
  await click(p, "Manage Menu vocabulary");
  await click(p, "Placement check");
  await ready(p, ".probe");
  assert.equal(await p.innerText(".probe"), drinks.probe);
  assert.doesNotMatch(await p.innerText(".placement"), /\b(?:tea|coffee)\b/i);
  await click(p, "Check myself");
  await ready(p, ".probe-answer");
  assert.equal(await p.textContent(".placement .subject"), drinks.title);
  assert.match(await p.innerText(".probe-answer"), /tea.*coffee/i);
  await p.reload();
  await ready(p, ".probe");
  assert.equal(await p.innerText(".probe"), drinks.probe);
  assert.doesNotMatch(await p.innerText(".placement"), /\b(?:tea|coffee)\b/i);
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS placement keeps translations hidden before comparison and after reload");
}

async function placement(p) {
  const name = "Ordering in Mandarin";
  if (!(await p.locator(".starter").first().isVisible()))
    await p.locator(".samples summary").first().click();
  await click(p, "Placement check for " + name);
  await ready(p, ".triage");
  await p.setViewportSize({ width: 1320, height: 860 });
  await screenshot(p, "triage");
  await p.getByLabel("Making a request", { exact: true }).selectOption("known");
  await click(p, "Begin check");
  await ready(p, ".probe");
  const key = decodeURIComponent(new URL(p.url()).hash.slice(1)).split("/").at(-1);
  const placed = cli("placement", key);
  assert.equal(placed.known, 0);
  assert.equal(placed.question.node, "request");
  assert.equal(cli("ask", key).ask, placed.question.node);
  assert.equal(await p.textContent(".probe"), placed.question.probe);
  await p.getByLabel("How do you expect to do?").selectOption("yes");
  await p.getByLabel("Your response").fill("Do not save this text.");
  assert.equal(await p.locator(".probe-answer").count(), 0);
  await click(p, "Check myself");
  await ready(p, ".rubric");
  assert.match(await p.innerText(".probe-answer"), /我想要两杯咖啡/);
  assert.equal(cli("placement", key).revision, placed.revision);
  await screenshot(p, "probe");
  await click(p, "I got it");
  await p.getByText(/The server asks “茶还是咖啡？”/).waitFor();
  await p.reload();
  await ready(p, ".probe");
  assert.equal(await p.getByLabel("Your response").inputValue(), "");
  await p.setViewportSize({ width: 320, height: 740 });
  await ensureFits(p);
  await click(p, "Question is unclear");
  await p.getByText("Where to start").waitFor();
  await ensureFits(p);
  await screenshot(p, "placement");
  const after = cli("placement", key);
  assert.equal(after.demonstrated, 2);
  assert.equal(after.unknown, 0);
  assert.deepEqual(after.skipped, ["conversation"]);
  assert.deepEqual(after.ready_for, ["request"]);
  assert.deepEqual(after.needs_performance, ["request"]);
  const raw = fs.readFileSync(path.join(env.XDG_DATA_HOME, "benkyou/goals/" + key + ".json"), "utf8");
  assert(!raw.includes("Do not save this text."));
  const lesson = await press(p, "new", "Start studying");
  assert.equal(lesson.prompt.node, "request");
  assert.equal(lesson.inventory.due, 0);
  await click(p, "Finish");
  await press(p, "finish", "Finish session");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS placement, prior, saved probe, frontier, skill gate, customized start");
}

async function agenda(p) {
  const course = cli("schema", "--study", "--sample", "algorithms");
  course.goal.target = "Practice plan";
  course.goal.deadline = "2032-02-29";
  const file = path.join(base, "agenda.json");
  fs.writeFileSync(file, JSON.stringify(course));
  cli("init", "plan", "--from", file);
  cli("seed", "plan", "--known", "trace");
  cli("record", "plan", "trace", "fail");
  cli("record", "plan", "explain", "skip");
  cli("next", "plan");
  cli("next", "plan", "--note", "Private note should stay local.");
  cli("next", "plan", "--finish");
  await p.reload();
  await click(p, "Manage Practice plan");
  await click(p, "Course health");
  await ready(p, ".agenda");
  assert((await p.innerText(".agenda")).includes("2032-02-29"));
  assert((await p.innerText(".stat >> nth=0")).includes("100%"));
  assert(
    await p
      .locator(".stat strong")
      .first()
      .evaluate((strong) => {
        const label = document.createRange();
        label.selectNodeContents(strong);
        return label.getClientRects().length === 1;
      })
  );
  assert.deepEqual(cli("agenda", "plan").probes_needing_rewrite, ["explain"]);
  await p.setViewportSize({ width: 1260, height: 850 });
  await screenshot(p, "health");
  await p.setViewportSize({ width: 320, height: 720 });
  await ensureFits(p);
  await p.getByText("Replace unclear probes (1)", { exact: true }).click();
  await ensureFits(p);
  const download = p.waitForEvent("download");
  await click(p, "Download course brief");
  const shared = fs.readFileSync(await (await download).path(), "utf8");
  assert(!shared.includes("Private note"));
  assert(!shared.includes("submission"));
  assert.deepEqual(JSON.parse(shared), cli("agenda", "plan").brief);
  await click(p, "Topics & progress");
  await ready(p, ".topic-entry");
  await click(p, "Course health");
  const first = await press(p, "new", "Practice Remember the earliest index");
  assert.equal(first.options.topic, "trace");
  await click(p, "Finish");
  await press(p, "finish", "Finish session");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS deadline, calibration, blocked topics, focused practice and private course brief");
}

async function dailyPlan(p) {
  const file = path.join(base, "reading.txt");
  const count = 90;
  fs.writeFileSync(file, Array.from({ length: count }, (_, i) => "Card " + i + " :: " + i).join("\n"));
  const initial = cli("init", "reading", "--pairs", file, "--title", "Daily reading");
  const deadline = new Date((initial.study.today + 5) * 86400000).toISOString().slice(0, 10);
  await p.reload();
  await click(p, "Manage Daily reading");
  await click(p, "Course health");
  await ready(p, ".agenda");
  await click(p, "Edit set");
  await click(p, "Edit details");
  await p.getByLabel("Target date").fill(deadline);
  await click(p, "Save details");
  await p.getByText("Target date · " + deadline, { exact: true }).waitFor();
  await click(p, "Course health");
  await ready(p, ".agenda");
  const requests = p.locator(".agenda-requests .topic-entry");
  assert.equal(await requests.count(), 0);
  await p.getByText("Add variety where useful (" + count + ")", { exact: true }).click();
  await ready(p, ".agenda-requests .topic-entry");
  assert.equal(await requests.count(), 30);
  await click(p, "Show more requests");
  assert.equal(await requests.count(), 60);
  await ensureFits(p);
  const daily = cli("agenda", "reading").pace.minutes_per_day;
  const s = await press(p, "new", "Study for " + daily + " min");
  assert.equal(s.options.minutes, daily);
  assert.equal(s.options.mode, "mix");
  await click(p, "Finish");
  await press(p, "finish", "Finish session");
  await click(p, "All sets");
  await ready(p, ".goal-row");
  console.log("PASS deadline to study session and paged course requests");
}

async function ankiHandoff(p) {
  const file = path.join(base, "recall.txt");
  fs.writeFileSync(file, "茶 :: tea");
  cli("init", "handoff", "--pairs", file, "--title", "Anki handoff");
  const note = cli("anki", "handoff").notes.q1;
  const fields = Object.fromEntries(Object.entries(note.fields).map(([k, value]) => [k, { value }]));
  const mock = createServer(async (req, res) => {
    let body = "";
    for await (const chunk of req) body += chunk;
    const { action, params } = JSON.parse(body);
    let result;
    if (action === "version") result = 6;
    else if (action === "findCards") result = /is:new|is:suspended/.test(params.query) ? [] : [1];
    else if (action === "cardsInfo")
      result = [
        { cardId: 1, deckName: note.deckName, modelName: note.modelName, fields, reps: 2, lapses: 0 },
      ];
    else throw new Error("Unexpected Anki write " + action);
    const response = JSON.stringify({ result, error: null });
    res.writeHead(200, { "Content-Length": Buffer.byteLength(response) });
    res.end(response);
  });
  mock.listen(0, "127.0.0.1");
  await once(mock, "listening");
  try {
    const addr = "127.0.0.1:" + mock.address().port;
    const proc = spawn(bin, ["anki", "handoff", "--use-anki", "--anki-addr", addr], { env });
    proc.stderr.pipe(process.stderr);
    assert.equal((await once(proc, "exit"))[0], 0);
  } finally {
    mock.close();
  }
  await p.reload();
  await press(p, "new", "Start Anki handoff");
  await p.fill("#answer", "tea");
  const checked = await press(p, "answer", "Check answer");
  assert.equal(checked.credit.due_day, null);
  assert.match(await p.innerText("#app"), /Anki handles the next review/);
  await press(p, "continue", "Continue");
  await click(p, "All sets");
  await click(p, "Manage Anki handoff");
  await click(p, "Course health");
  await ready(p, ".agenda");
  assert.match(await p.innerText(".agenda"), /1 due .*1 local review handed off to Anki/s);
  await ensureFits(p);
  await click(p, "All sets");
  cli("anki", "handoff", "--local");
  assert.equal(cli("overview", "handoff").inventory.waiting, 1);
  await p.reload();
  await ready(p, ".goal-row");
  console.log("PASS Anki snapshot, local handoff, offline study and return to local reviews");
}

async function main() {
  const server = spawn(bin, ["study", "--no-open"], { env });
  let browser;
  try {
    const [data] = await once(server.stdout, "data");
    const url = String(data).trim();
    browser = await chromium.launch({
      headless: true,
      executablePath: process.env.CHROMIUM || undefined,
    });
    const p = await browser.newPage({ viewport: { width: 1320, height: 860 } });
    // A cold container can start multiple jobs to gate a new exercise.
    p.setDefaultTimeout(process.env.BENKYOU_BROWSER_CODE === "1" ? 60000 : 15000);
    const errors = [],
      external = [];
    p.on("pageerror", (e) => {
      console.error(e);
      errors.push(e.message);
    });

    p.on("request", (r) => {
      if (new URL(r.url()).origin !== new URL(url).origin) external.push(r.url());
    });
    await p.goto(url);
    await ready(p, ".starter");
    await screenshot(p, "library");
    for (const width of [320, 390, 600, 770, 850, 1024, 1366]) {
      await p.setViewportSize({ width, height: 800 });
      await ensureFits(p);
    }
    await drafts(p, browser);
    await build(p);
    await mixedBuilder(p);
    await sample(p, "mandarin");
    await sample(p, "chemistry");
    if (process.env.BENKYOU_BROWSER_CODE === "1") {
      await sample(p, "algorithms");
      await sample(p, "workshop");
      await externalEditor(p);
      await portable(p);
    }
    await formatting(p);
    await management(p);
    await placementClues(p);
    await placement(p);
    await agenda(p);
    await dailyPlan(p);
    await ankiHandoff(p);
    await drills(p);
    await noteFiles(p);
    await importDrills(p);
    await pickTask(p);
    await click(p, "Close study room");
    await p.locator("dialog").getByRole("button", { name: "Close study room", exact: true }).click();
    await ready(p, ".closed");
    assert.deepEqual(errors, []);
    assert.deepEqual(external, []);
    console.log("PASS local resources, 320–1366 px, clean shutdown");
    if (process.env.BENKYOU_BROWSER_CODE === "1") await fixedQueue(browser);
  } finally {
    if (browser) await browser.close();
    if (server.exitCode == null) server.kill();
    fs.rmSync(base, { recursive: true, force: true });
  }
}
main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
