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

// Populate this only when a code question is chosen. No runner is needed
// to browse the two bundled problems or the learner's own exercise bank.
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
          case_sensitive: listField("Answer matching", [
            ["loose", "Ignore capitalization"],
            ["exact", "Match capitalization"],
          ]),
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
      if (k === "fluency") {
        tabs[k].target_ms = primary("Target time in milliseconds", {
          type: "number", min: 100, max: 60000, value: 3000,
          help: "Allow time to type. Aim for four correct timed answers in five tries and a median at or below this time.",
        });
      }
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
    help: "One pair per line. Use :: or a tab between the two sides.",
  });
  const file = field("Course file", {
    type: "file",
    accept: ".json,application/json",
    required: true,
    help: existing
      ? "Choose an array of new items, or a JSON object with items and any new nodes and edges."
      : "Choose a Benkyou goal or course JSON file. This creates a new copy with fresh progress.",
  });
  const start = listField("After importing", [["study", "Start studying"], ["placement", "Check my level first"]]);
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
    if (mode === "course") fields.replaceChildren(file.wrapper, ...(existing ? [] : [start.wrapper]));
    else if (mode === "build") fields.replaceChildren(heading, rows, add);
    else fields.replaceChildren(heading, pairs.wrapper);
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
        if (source.size > 7 * 1024 * 1024)
          throw new Error("Use the CLI to import files larger than 7 MiB.");
        data = { kind: mode, course: JSON.parse(await source.text()) };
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
      } else data = { kind: mode, title: target, pairs: pairs.input.value };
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
    }
  });
}
