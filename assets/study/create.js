// The small builder writes the same public course format as a tutoring agent.
// A worked example travels with its question and has no grade of its own.
function field(label, options = {}) {
  const { area, help, ...attrs } = options;
  const input = h(area ? "textarea" : "input", attrs);
  const wrapper = h("label", { class: "field" }, label, input, help && text("small muted", help));
  return { input, wrapper };
}
function listField(label, choices) {
  const input = h("select", {}, ...choices.map(([key, value]) => h("option", { value: key }, value)));
  return { input, wrapper: h("label", { class: "field" }, label, input) };
}
function answerMatching() {
  return listField("Answer matching", [
    ["loose", "Ignore capitalization"],
    ["exact", "Match capitalization"],
  ]);
}
function drillTarget() {
  return field("Target time in milliseconds", {
    type: "number",
    required: true,
    min: 100,
    max: 60000,
    value: 3000,
    help: "Allow time to type. Aim for four correct timed answers in five tries and a median at or below this time.",
  });
}

// Populate this only when a code question is chosen. No runner is needed
// to browse the bundled problems or the learner's own exercise bank.
function problemPicker(fields, prompt) {
  const selector = listField("Choose a problem", [
    ["", "Select a problem…"],
    ["manual", "Enter a digest"],
  ]);
  const help = para("small muted", "Loading local exercises…");
  const choices = new Map();
  let previous = "";
  const pick = () => {
    const manual = selector.input.value === "manual";
    const selected = choices.get(selector.input.value);
    for (const f of Object.values(fields)) {
      f.wrapper.hidden = !manual;
      f.input.disabled = !manual;
    }
    if (!prompt.value.trim() || prompt.value === previous) {
      prompt.value = selected?.title || "";
      prompt.dispatchEvent(new Event("input"));
    }
    previous = selected?.title || "";
  };
  selector.input.required = true;
  selector.input.addEventListener("change", pick);
  pick();
  api("exercises")
    .then((items) => {
      const starter = h("optgroup", { label: "Included problems" });
      const bank = h("optgroup", { label: "Your exercise bank" });
      for (const item of items) {
        choices.set(item.exercise, item);
        const label = item.builtin
          ? item.title + " · " + item.kind
          : item.title + " · " + item.node + " · " + item.exercise.slice(0, 8);
        (item.builtin ? starter : bank).append(h("option", { value: item.exercise }, label));
      }
      selector.input.append(starter);
      if (bank.children.length) selector.input.append(bank);
      help.textContent =
        "To add your own problem, validate it with benkyou gate. An isolated runner is required to practice.";
    })
    .catch((error) => {
      help.textContent = error.message;
    });
  return {
    controls: [selector.wrapper, help],
    selected: () => choices.get(selector.input.value),
  };
}

function editorRow() {
  const select = h(
    "select",
    { "aria-label": "Question type" },
    ...Object.entries({
      recall: "Short answer",
      fluency: "Fluency drill",
      choice: "Multiple choice",
      number: "Calculation",
      sequence: "Put in order",
      self: "Self-assessment",
      code: "Code challenge",
    }).map(([v, l]) => h("option", { value: v }, l))
  );
  const row = h("details", { class: "build-row", open: true });
  const prompt = field("Prompt", {
    area: true,
    rows: 2,
    required: true,
    placeholder: "What should you be able to do?",
  });
  const intro = field("Worked example before the question", { area: true, rows: 3 });
  const hint = field("Hint");
  const explanation = field("Explanation after answering", { area: true, rows: 2 });
  const source = field("Source (optional)", { placeholder: "Book, section or link" });
  const holder = div("stack compact");
  const tabTitle = text("row-label", "New question");
  const tabs = {};
  let picker;
  function render() {
    const k = select.value;
    if (!tabs[k]) {
      const multi = (label, help) => field(label, { area: true, required: true, rows: 3, help });
      const primary = (label, attrs = {}) => field(label, { required: true, ...attrs });
      tabs[k] = {
        [k === "fluency" ? "fluency" : "recall"]: {
          answers: multi("Accepted answers", "One answer per line."),
          case_sensitive: answerMatching(),
        },
        choice: {
          choices: multi(
            "Options",
            "One per line. Put the correct answer first. The options will be shuffled."
          ),
        },
        sequence: {
          parts: multi("Pieces in the right order", "One piece per line. Each piece can be used once."),
          separator: listField("Join pieces with", [
            ["space", "Spaces"],
            ["none", "No spaces"],
            ["arrow", "Arrows (→)"],
          ]),
        },
        number: {
          value: primary("Expected value", { type: "number", step: "any" }),
          tolerance: primary("Allowed difference", { type: "number", step: "any", min: 0, value: 0 }),
          unit: field("Unit (optional)", { placeholder: "e.g. mol" }),
        },
        self: {
          rubric: multi("How to assess your work", "One criterion per line."),
          sample: field("Model answer (optional)", { area: true, rows: 3 }),
        },
        code: {
          exercise: primary("Full exercise digest", {
            pattern: "[a-f0-9]{64}",
            help: "Use a validated item from benkyou items.",
          }),
          node: primary("Exercise concept ID", { help: "Must match the identifier in the exercise." }),
        },
      }[k];
      if (k === "fluency") tabs[k].target_ms = drillTarget();
      if (k === "code") picker = problemPicker(tabs[k], prompt.input);
    }
    holder.replaceChildren(...Object.values(tabs[k]).map((f) => f.wrapper));
    if (k === "code") holder.prepend(...picker.controls);
  }
  render();
  select.addEventListener("change", render);
  prompt.input.addEventListener("input", () => {
    tabTitle.textContent = prompt.input.value.trim() || "New question";
  });
  row.append(
    h("summary", {}, tabTitle, icon("down", 16)),
    div(
      "stack compact",
      select,
      prompt.wrapper,
      holder,
      h(
        "details",
        { class: "teaching" },
        h("summary", {}, "Add a lesson, hint or explanation"),
        div("stack compact", intro.wrapper, hint.wrapper, explanation.wrapper, source.wrapper)
      ),
      button("link danger", "Remove question", () => row.remove())
    )
  );
  row.material = (i) => {
    const k = select.value;
    const values = Object.fromEntries(
      Object.entries(tabs[k]).map(([key, f]) => [key, f.input.value.trim()])
    );
    const problem = k === "code" && picker.selected();
    if (problem) {
      values.exercise = problem.exercise;
      values.node = problem.node;
    }
    const node = values.node || "topic-" + i;
    const id = "question-" + i;
    const question = prompt.input.value.trim();
    const meta = {
      id,
      node,
      kind: k,
      prompt: question,
      hint: hint.input.value.trim() || null,
      explanation: explanation.input.value.trim() || null,
      source: source.input.value.trim() || null,
    };
    for (const key of ["answers", "choices", "rubric", "parts"]) {
      if (key in values)
        values[key] = values[key]
          .split(/\r?\n/)
          .map((s) => s.trim())
          .filter(Boolean);
    }
    if (k === "choice") values.answer = values.choices[0];
    if (k === "recall" || k === "fluency") values.case_sensitive = values.case_sensitive === "exact";
    if (k === "fluency") values.target_ms = Number(values.target_ms);
    if (k === "sequence") values.separator = { space: " ", none: "", arrow: " → " }[values.separator];
    if (k === "number") {
      values.value = Number(values.value);
      values.tolerance = Number(values.tolerance);
      if (!values.unit) delete values.unit;
    }
    if (k === "self" && !values.sample) delete values.sample;
    const items = [];
    if (intro.input.value.trim())
      items.push({
        id: "lesson-" + i,
        node,
        kind: "lesson",
        prompt: "Worked example",
        body: intro.input.value.trim(),
      });
    items.push({ ...meta, ...values });
    return {
      node: {
        id: node,
        title: [...question].slice(0, 70).join(""),
        kind: k === "fluency" ? "tool" : k === "self" || k === "code" ? "skill" : "concept",
        probe: question,
        cost_minutes: k === "code" ? 10 : 2,
        relevance: 1,
        provenance: "user",
        gradable: k === "code" || k === "fluency",
      },
      items,
    };
  };
  return row;
}
function createDialog(initial = "pairs", existing = null) {
  const switcher = div("switcher");
  const name = field("Set name", { required: true, placeholder: "e.g. Art history", maxlength: 120 });
  const pairs = field("Questions and answers", {
    area: true,
    rows: 6,
    required: true,
    placeholder: "Who painted The Starry Night? :: Vincent van Gogh\nWhich year? :: 1889",
    help: "Paste prompt :: answer pairs, a table, Markdown Q: and A: lines or cloze notes.",
  });
  const format = listField("Text format", [
    ["auto", "Detect automatically"],
    ["pairs", "Prompt :: answer"],
    ["csv", "CSV"],
    ["tsv", "Tab-separated values"],
    ["markdown", "Markdown Q&A or cloze"],
    ["anki", "Anki notes in plain text"],
  ]);
  const upload = field("Load notes from a file", {
    type: "file",
    accept: ".txt,.csv,.tsv,.md,.markdown,text/plain,text/csv",
  });
  const preview = h("div", { class: "text-preview", "aria-live": "polite", hidden: true });
  const style = listField("Practice type", [
    ["recall", "Spaced recall"],
    ["fluency", "Fluency drills"],
  ]);
  const matching = answerMatching();
  const timing = drillTarget();
  const summary = text("", "Answer matching & timing");
  const settings = h(
    "details",
    { class: "import-settings" },
    h("summary", {}, summary, icon("down")),
    div("stack compact", div("import-options", style.wrapper, matching.wrapper), timing.wrapper)
  );
  function grading() {
    const timed = style.input.value === "fluency";
    timing.wrapper.hidden = timing.input.disabled = !timed;
    const custom = [];
    if (timed) custom.push("Fluency drills");
    if (matching.input.value === "exact") custom.push("Match capitalization");
    summary.textContent = custom.length ? custom.join(" · ") : "Answer matching & timing";
  }
  grading();
  function textData() {
    const data = {
      pairs: pairs.input.value,
      format: format.input.value,
      case_sensitive: matching.input.value === "exact",
    };
    if (!timing.input.disabled) {
      if (!timing.input.validity.valid) {
        settings.open = true;
        timing.input.focus();
        throw new Error("Choose a whole number of milliseconds from 100 to 60000.");
      }
      data.target_ms = timing.input.valueAsNumber;
    }
    return data;
  }
  let version = 0;
  function resetPreview() {
    version++;
    preview.hidden = true;
    d.querySelector(".form-error").hidden = true;
  }
  pairs.input.addEventListener("input", resetPreview);
  format.input.addEventListener("change", resetPreview);
  settings.addEventListener("input", () => {
    grading();
    resetPreview();
  });
  async function previewText() {
    resetPreview();
    const request = version;
    try {
      const result = await api("preview-text", textData());
      if (request !== version || !d.open) return;
      const first = result.items[0];
      const rule =
        first.kind === "fluency" ? "Fluency drills · " + drillTime(first.target_ms) : "Spaced recall";
      preview.replaceChildren(
        h("strong", {}, plural(result.count, "question") + (result.count > 3 ? " · First 3 shown" : "")),
        para("small muted", rule, first.case_sensitive && " · Match capitalization"),
        ...result.items.map((item) =>
          div("", para("pre", item.prompt), para("small pre muted", "Answer · " + item.answers[0]))
        )
      );
      preview.hidden = false;
      preview.scrollIntoView({ block: "nearest" });
    } catch (error) {
      if (request === version && d.open) dialogError(d, error);
    }
  }
  upload.input.addEventListener("change", async () => {
    const source = upload.input.files[0];
    if (!source) return;
    resetPreview();
    const request = version;
    try {
      if (source.size > 7 * 1024 * 1024) throw new Error("Use the CLI for files larger than 7 MiB.");
      const value = new TextDecoder("utf-8", { fatal: true }).decode(await source.arrayBuffer());
      if (request !== version || !d.open) return;
      pairs.input.value = value;
      if (!existing && !name.input.value)
        name.input.value = source.name.replace(/\.[^.]+$/, "").slice(0, 120);
      await previewText();
    } catch (error) {
      if (request === version && d.open) dialogError(d, error);
    }
  });
  const textOptions = div("import-options", upload.wrapper, format.wrapper);
  const check = button("secondary", "Preview questions", previewText);
  const file = field("Course file", {
    type: "file",
    accept: ".json,application/json",
    required: true,
    help: existing
      ? "Choose an array of new items, or a JSON object with items and any new nodes and edges."
      : "Choose a Benkyou goal, course or exercise bundle. This creates a new copy with fresh progress.",
  });
  const validate = h("input", { type: "checkbox" });
  const warning = h(
    "div",
    { class: "bundle-warning", hidden: true },
    para(
      "",
      "This file includes executable exercises. Import only material you trust. Benkyou will run the supplied solutions and checks in the local isolated runner."
    ),
    h("label", {}, validate, "Validate bundled exercises on this machine")
  );
  async function readCourse(source) {
    if (source.size > 7 * 1024 * 1024) throw new Error("Use the CLI to import files larger than 7 MiB.");
    return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(await source.arrayBuffer()));
  }
  file.input.addEventListener("change", async () => {
    const source = file.input.files[0];
    validate.checked = false;
    warning.hidden = true;
    if (!source || existing) return;
    try {
      const data = await readCourse(source);
      if (file.input.files[0] === source) warning.hidden = data?.format !== "benkyou-bundle-v1";
    } catch (error) {
      if (file.input.files[0] === source && d.open) dialogError(d, error);
    }
  });
  const start = listField("After importing", [
    ["study", "Start studying"],
    ["placement", "Check my level first"],
  ]);
  const rows = div("builder", editorRow());
  const add = button(
    "secondary",
    "Add question",
    () => {
      const row = editorRow();
      rows.append(row);
      row.querySelector("textarea").focus();
    },
    icon("plus", 16),
    "Add question"
  );
  const fields = div("stack");
  let mode;
  function pick(next) {
    mode = next;
    switcher.replaceChildren(
      ...Object.entries({ pairs: "Paste pairs", build: "Build a set", course: "Import JSON" }).map(
        ([k, label]) => button("tab" + (k === mode ? " selected" : ""), label, () => pick(k))
      )
    );
    const heading = existing ? para("muted", "Add to " + existing.target) : name.wrapper;
    if (mode === "course")
      fields.replaceChildren(file.wrapper, ...(existing ? [] : [warning, start.wrapper]));
    else if (mode === "build") fields.replaceChildren(heading, rows, add);
    else fields.replaceChildren(heading, textOptions, pairs.wrapper, settings, check, preview);
  }
  pick(initial);
  const submit = h(
    "button",
    { type: "submit", class: "primary" },
    existing ? "Add activities" : "Create & study",
    icon("arrow", 17)
  );
  const form = h("form", { class: "stack" }, switcher, fields, div("footer", submit));
  const d = dialog(existing ? "Add activities" : "New study set", form);
  form.addEventListener(
    "invalid",
    (e) => {
      const details = e.target.closest("details");
      if (details) details.open = true;
    },
    true
  );
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    submit.disabled = true;
    try {
      const target = existing?.target || name.input.value.trim();
      let data;
      if (mode === "course") {
        const source = file.input.files[0];
        const course = await readCourse(source);
        if (file.input.files[0] !== source || mode !== "course")
          throw new Error("Choose the file to import.");
        if (course?.format === "benkyou-bundle-v1") {
          if (existing) throw new Error("Import a bundle as a new study set.");
          warning.hidden = false;
          if (!validate.checked) throw new Error("Confirm local exercise validation before importing.");
          data = { kind: "bundle", bundle: course, validate_code: true };
          submit.textContent = "Validating exercises…";
        } else data = { kind: mode, course };
      } else if (mode === "build") {
        if (!rows.children.length) throw new Error("Add at least one question.");
        const questions = Array.from(rows.children, (row, i) => row.material(i + 1));
        const nodes = [...new Map(questions.map((q) => [q.node.id, q.node])).values()];
        data = {
          kind: existing ? "build" : "course",
          course: {
            goal: { id: target, target, budget_hours: 1 },
            nodes,
            edges: [],
            items: questions.flatMap((q) => q.items),
          },
        };
      } else data = { kind: mode, title: target, ...textData() };
      if (existing) {
        await api("add?goal=" + encodeURIComponent(existing.key), data);
        d.close();
        await leave();
        return;
      }
      const created = await api("create", data);
      d.close();
      if (mode === "course" && start.input.value === "placement") await openPlacement(created.key);
      else await enter(created.key, "open", { ...state.options, mode: "mix" });
    } catch (error) {
      if (d.open) dialogError(d, error);
      else notify(error);
    } finally {
      submit.disabled = false;
      if (submit.textContent === "Validating exercises…")
        submit.replaceChildren("Create & study", icon("arrow", 17));
    }
  });
}
