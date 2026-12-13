// Edit a snapshot. Every write is checked against the course that was
// opened, including when a terminal or a second tab changes a prerequisite.
function editDialog(heading, fields, label, send, destructive = false) {
  const save = h(
    "button",
    { type: "submit", class: destructive ? "primary destructive" : "primary" },
    label
  );
  const form = h(
    "form",
    { class: "stack compact" },
    ...fields,
    div(
      "footer",
      button("secondary", "Cancel", () => d.close()),
      save
    )
  );
  const d = dialog(heading, form);
  form.onsubmit = async (event) => {
    event.preventDefault();
    save.disabled = true;
    try {
      await send();
      d.close();
    } catch (error) {
      dialogError(d, error);
    } finally {
      save.disabled = false;
    }
  };
}

function editQuestion(item, save) {
  const fields = [
    para(
      "muted small",
      "Corrections keep this activity’s notes and review history. Add a new activity for a different task."
    ),
  ];
  const changes = [];
  function add(key, label, options = {}, convert = (s) => s.trim()) {
    const current = item[key];
    const f = field(label, {
      value: Array.isArray(current) ? current.join("\n") : (current ?? ""),
      ...options,
    });
    fields.push(f.wrapper);
    changes.push((next) => {
      const value = f.input.value;
      // Avoid rewriting a multiline answer, unusual whitespace or a
      // high-precision number just because its prompt was corrected.
      if (value === initial) return;
      if (!value.trim() && !options.required && key !== "separator") delete next[key];
      else next[key] = convert(value);
    });
    const initial = f.input.value;
  }
  function lines(key, label) {
    add(key, label, { area: true, rows: 4, required: true, help: "One per line." }, (v) =>
      v
        .split(/\r?\n/)
        .map((s) => s.trim())
        .filter(Boolean)
    );
  }
  add("prompt", "Prompt", { area: true, rows: 3, required: true });
  switch (item.kind) {
    case "lesson":
      add("body", "Lesson", { area: true, rows: 8, required: true });
      break;
    case "fluency":
    case "recall": {
      if (item.kind === "fluency")
        fields.push(
          para(
            "small muted",
            "Target " + drillTime(item.target_ms) + ". Add a new drill to train at a different speed."
          )
        );
      lines("answers", "Accepted answers");
      const match = answerMatching();
      match.input.value = item.case_sensitive ? "exact" : "loose";
      fields.push(match.wrapper);
      changes.push((next) => {
        next.case_sensitive = match.input.value === "exact";
      });
      break;
    }
    case "choice":
      lines("choices", "Options");
      add("answer", "Correct option", { required: true, help: "Match the text of an option exactly." });
      break;
    case "sequence":
      lines("parts", "Pieces in the right order");
      add("separator", "Separator", { help: "Leave empty for no spaces." }, (s) => s);
      break;
    case "number":
      add("value", "Expected value", { type: "number", step: "any", required: true }, Number);
      add("tolerance", "Allowed difference", { type: "number", min: 0, step: "any" }, Number);
      add("unit", "Unit");
      break;
    case "self":
      lines("rubric", "Assessment criteria");
      add("sample", "Model answer", { area: true, rows: 3 });
      break;
    case "code":
      fields.push(para("small muted", "The program and checks stay tied to the same exercise."));
      break;
  }
  if (item.kind !== "lesson") {
    add("hint", "Hint", { area: true, rows: 2 });
    add("explanation", "Explanation", { area: true, rows: 3 });
  }
  add("seconds", "Estimated seconds", { type: "number", min: 1, max: 86400 }, Number);
  add("source", "Source");
  editDialog("Edit activity", fields, "Save activity", () => {
    const next = { ...item };
    for (const change of changes) change(next);
    return save({ action: "edit", item: next });
  });
}

async function editSet(g, filter = "") {
  const endpoint = "?goal=" + encodeURIComponent(g.key);
  const info = await api("editor" + endpoint);
  const { course, revision, shelf, archived } = info;
  const { target, deadline } = course.goal;
  state.page = "editing";
  const search = h("input", {
    type: "search",
    placeholder: "Find an activity",
    "aria-label": "Find an activity",
    value: filter,
  });
  const save = async (change, goBack = false) => {
    await api("manage" + endpoint, { revision, ...change });
    if (goBack) await leave();
    else await editSet(g, search.value);
  };
  const details = () => {
    const name = field("Set name", { required: true, maxlength: 200, value: target });
    const desc = field("Description", { area: true, rows: 3, value: course.description || "" });
    let date = field("Target date", { type: "date", value: deadline || "" });
    if (deadline && !date.input.value)
      date = field("Target date", {
        value: deadline,
        help: "Keep this description, clear it or enter a date in YYYY-MM-DD format.",
      });
    editDialog("Set details", [name.wrapper, desc.wrapper, date.wrapper], "Save details", () =>
      save({
        action: "rename",
        title: name.input.value,
        description: desc.input.value,
        deadline: date.input.value,
      })
    );
  };
  const trash = () => {
    const confirm = field("Set name to confirm", { required: true, autocomplete: "off" });
    editDialog(
      "Delete this set?",
      [
        para(
          "",
          "Move ",
          h("strong", {}, target),
          " and its notes, progress and sessions to local Trash. You can restore them from your library."
        ),
        confirm.wrapper,
      ],
      "Move to Trash",
      () => save({ action: "delete", confirm: confirm.input.value }, true),
      true
    );
  };
  const remove = (item) =>
    editDialog(
      "Delete activity?",
      [
        para("", item.prompt),
        para(
          "muted small",
          "This permanently removes the activity from the set. Previous attempts and notes stay in your history."
        ),
      ],
      "Delete permanently",
      () => save({ action: "delete_item", id: item.id }),
      true
    );
  const line = (item, inactive = false) => {
    const change = (action) => save({ action, id: item.id });
    const action = (verb, fn, cls = "link") => button(cls, verb + " " + item.prompt, fn, verb);
    const active = !inactive && info.active === item.id;
    const required =
      !inactive && course.nodes.find((n) => n.id === item.node)?.checkpoints?.includes(item.id);
    return div(
      "topic-entry",
      div(
        "topic-copy",
        text("eyebrow", inactive ? "Archived" : kinds[item.kind] + (required ? " · Required" : "")),
        para("", item.prompt)
      ),
      active
        ? para("small muted", "Finish this prompt to edit it.")
        : div(
            "item-tools",
            !inactive && action("Edit", () => editQuestion(item, save)),
            !required &&
              (inactive
                ? action("Restore", () => change("restore_item"))
                : action("Archive", () => change("archive_item"))),
            !required && action("Delete", () => remove(item), "link danger")
          )
    );
  };
  const list = div("topic-list");
  function render(limit = 40) {
    const q = search.value.toLowerCase().trim();
    const matches = course.items.filter((i) =>
      [i.prompt, i.id, i.node].some((s) => s.toLowerCase().includes(q))
    );
    list.replaceChildren(...matches.slice(0, limit).map((item) => line(item)));
    if (matches.length > limit)
      list.append(button("link", "Show more activities", () => render(limit + 40)));
    if (!matches.length)
      list.append(
        para(
          "muted",
          course.items.length ? "No activities match." : "Add questions to replace generated prompts."
        )
      );
  }
  search.oninput = () => render();
  render();
  const archive = archived ? "Restore set" : "Archive set";
  show(
    libraryHeader("library"),
    div(
      "wrap topic-intro",
      button("plain back", "All sets", () => leave(), icon("back", 17), "All sets"),
      text("eyebrow", "Edit study set"),
      title(1, target)
    ),
    div(
      "wrap study-layout topic-layout",
      div(
        "paper topics",
        div("section-bar", title(2, "Activities"), search),
        list,
        shelf.length
          ? h(
              "details",
              { class: "shelf" },
              h("summary", {}, "Archived activities (" + shelf.length + ")", icon("down")),
              ...shelf.map((i) => line(i, true))
            )
          : null
      ),
      div(
        "paper stack settings-card",
        title(2, "Set details"),
        course.description && para("muted", course.description),
        deadline && para("small", "Target date · ", deadline),
        button("secondary", "Edit details", details, icon("edit"), "Edit details"),
        button("secondary", "Course health", () => showAgenda(g.key)),
        button("secondary", archive, () => save({ action: "archive", archived: !archived }, true)),
        g.key !== "selected" && button("link danger", "Delete set", trash)
      )
    )
  );
}

async function trashDialog() {
  const rows = await api("trash");
  const d = dialog(
    "Local Trash",
    div(
      "stack",
      para(
        "muted",
        "Restoring also brings back your notes and progress. If the original name is in use, your restored copy gets a new identifier."
      ),
      ...rows.map((row) =>
        div(
          "topic-entry",
          div("topic-copy", h("strong", {}, row.title), para("small muted", row.name)),
          button(
            "link",
            "Restore " + row.title,
            async () => {
              try {
                await api("restore", { id: row.id });
                d.close();
                await leave();
              } catch (e) {
                dialogError(d, e);
              }
            },
            "Restore"
          )
        )
      ),
      !rows.length && para("muted", "Trash is empty.")
    )
  );
}
