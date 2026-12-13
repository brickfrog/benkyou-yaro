const modes = { mix: "Mixed", review: "Review", extra: "Extra practice" };

function libraryHeader(page) {
  document.title = "Benkyou · " + (page === "library" ? "Study sets" : "Notebook");
  const nav = (key, label) => button("tab" + (page === key ? " selected" : ""), label, () => leave(key));
  return h(
    "header",
    { class: "topbar" },
    div(
      "wrap bar",
      button("plain", "Benkyou home", () => leave(), wordmark()),
      h("nav", { "aria-label": "Main" }, nav("library", "Study sets"), nav("notebook", "Notebook")),
      div(
        "status",
        text("local", text("dot"), "On this device"),
        tool("power", "Close study room", quit)
      )
    )
  );
}
function settings() {
  const field = (value, max, label) =>
    h("input", { type: "number", min: 1, max, required: true, value, "aria-label": label });
  const minutes = field(state.options.minutes, 480, "Minutes");
  const size = field(state.options.size, 100, "Activities");
  const radio = Object.entries(modes).map(([key, label]) =>
    h(
      "label",
      { class: "mode-line" },
      h("input", { type: "radio", name: "mode", value: key, checked: key === state.options.mode }),
      div(
        "",
        h("strong", {}, label),
        para(
          "muted",
          {
            mix: "Due reviews, new material and a retry when you need it.",
            review: "Only due and starred prompts. A new set has no reviews yet.",
            extra: "Include familiar activities even if they aren’t due.",
          }[key]
        )
      )
    )
  );
  const form = h(
    "form",
    { class: "stack" },
    para(
      "muted",
      "Set a target for your next session. You can finish early or take a break at any time."
    ),
    div("form-pair", h("label", {}, "Minutes", minutes), h("label", {}, "Activity limit", size)),
    h("fieldset", {}, h("legend", {}, "What to practice"), ...radio),
    para(
      "small muted",
      "Activity times are estimates. You won’t be cut off mid-answer. Sessions in progress keep their current plan."
    ),
    div("footer", h("button", { class: "primary", type: "submit" }, "Apply settings"))
  );
  const d = dialog("Session plan", form);
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    state.options = {
      minutes: Number(minutes.value),
      size: Number(size.value),
      mode: new FormData(form).get("mode"),
    };
    d.close();
    renderLibrary();
  });
}
function planButton() {
  const o = state.options;
  return button(
    "plan-btn",
    "Session plan",
    settings,
    icon("clock", 17),
    o.minutes + " min",
    text("sep", "·"),
    modes[o.mode],
    text("plan-count", "·  " + o.size + " max"),
    icon("settings", 17)
  );
}
function starter(sample) {
  const { category, activities: n, seconds } = sample;
  const minutes = Math.max(1, Math.round(seconds / 60)) + " min";
  const create = (place, topic = null) =>
    exclusive("Adding your set…", async () => {
      const created = await api("create", { kind: "sample", sample: sample.id });
      const query = "?goal=" + encodeURIComponent(created.key);
      if (place) {
        placementPage(created.key, await api("placement" + query), "triage");
        return;
      }
      const options = { ...state.options, mode: "mix", topic };
      const session = await api("study" + query, { action: "open", options });
      state.key = created.key;
      state.elapsed = 0;
      receive(session);
    });
  function chooseTask() {
    const d = dialog(
      "Pick a task",
      div(
        "stack",
        para(
          "muted",
          "Start a fresh set with one focused session. The other tasks stay in your library."
        ),
        sample.tasks.map((t) =>
          button(
            "secondary",
            t.title,
            () => {
              d.close();
              return create(false, t.id);
            },
            t.title,
            text("muted small", t.minutes + " min")
          )
        )
      )
    );
  }
  return h(
    "article",
    { class: "starter" },
    artwork(sample.id),
    div(
      "starter-copy",
      text("eyebrow", category),
      title(
        3,
        button("starter-title", "Start " + sample.title, () => create(false), sample.title)
      ),
      para("muted", sample.description),
      div(
        "starter-footer",
        text(
          "small",
          icon("layers", 16),
          plural(n, "activity", "activities"),
          text("sep", "·"),
          minutes
        ),
        text("round-arrow", icon("arrow", 19))
      ),
      sample.placement
        ? button(
            "link placement-link",
            "Placement check for " + sample.title,
            () => create(true),
            "Placement check"
          )
        : sample.tasks.length > 1 &&
            button("link placement-link", "Pick a task in " + sample.title, chooseTask, "Pick a task")
    )
  );
}
function goalRow(g) {
  if (g.error) return div("goal-row bad", div("", title(3, g.name), para("muted", g.error)));
  const inv = g.inventory;
  const progress = g.in_progress
    ? plural(g.completed, "activity", "activities") + " done this session"
    : inv.due
      ? plural(inv.due, "review") + " due"
      : inv.new
        ? inv.new + " available"
        : inv.next_due
          ? "Next review " + when(inv.next_due, g.today)
          : inv.anki
            ? plural(inv.anki, "review") + " in Anki"
            : "No reviews due";
  const label = g.in_progress ? "Resume" : g.sessions ? "Study" : "Start";
  const open = button(
    "goal-row",
    label + " " + g.target,
    () => enter(g.key, g.in_progress ? "open" : "new"),
    text("initial", icon(g.has_code ? "code" : "book", 21)),
    div(
      "goal-title",
      title(3, g.target),
      text(
        "muted small",
        progress,
        " · ",
        plural(inv.activities, "activity", "activities"),
        g.deadline && " · Target " + g.deadline
      )
    ),
    div(
      "goal-meter",
      text("small muted", inv.demonstrated + " of " + inv.topics + " topics demonstrated"),
      h("progress", { max: inv.topics, value: inv.demonstrated, "aria-label": "Topics demonstrated" })
    ),
    text("go", label, icon("arrow", 17))
  );
  return div(
    "goal-entry",
    open,
    tool("settings", "Manage " + g.target, () => manage(g))
  );
}
function manage(g) {
  const inv = g.inventory;
  const exportSet = async (bundle = false) => {
    try {
      const course = await api((bundle ? "bundle" : "export") + "?goal=" + encodeURIComponent(g.key));
      downloadText(
        g.name + (bundle ? ".bundle.json" : ".json"),
        JSON.stringify(course, null, 2) + "\n",
        "application/json"
      );
    } catch (e) {
      dialogError(d, e);
    }
  };
  const d = dialog(
    g.target,
    div(
      "stack",
      para(
        "muted",
        plural(inv.activities, "activity", "activities") +
          " · " +
          plural(inv.topics, "topic") +
          " · " +
          plural(g.sessions, "session")
      ),
      button(
        "secondary",
        "Course health",
        () => {
          d.close();
          return showAgenda(g.key);
        },
        icon("book"),
        "Course health"
      ),
      !g.in_progress &&
        g.placement &&
        button(
          "secondary",
          "Placement check",
          () => {
            d.close();
            return openPlacement(g.key);
          },
          icon("check"),
          "Placement check"
        ),
      button(
        "secondary",
        "Topics & progress",
        () => {
          d.close();
          return showTopics(g.key);
        },
        icon("layers"),
        "Topics & progress"
      ),
      div(
        "mode-row",
        !g.in_progress &&
          button(
            "secondary",
            "Review now",
            () => {
              d.close();
              return enter(g.key, "new", { ...state.options, mode: "review" });
            },
            icon("repeat"),
            "Review now"
          ),
        !g.in_progress &&
          button(
            "secondary",
            "Extra practice",
            () => {
              d.close();
              return enter(g.key, "new", { ...state.options, mode: "extra" });
            },
            icon("play"),
            "Extra practice"
          )
      ),
      button(
        "primary",
        "Add activities",
        () => {
          d.close();
          createDialog("pairs", g);
        },
        icon("plus"),
        "Add activities"
      ),
      div(
        "mode-row",
        button(
          "secondary",
          "Edit set",
          () => {
            d.close();
            return editSet(g);
          },
          icon("edit"),
          "Edit set"
        ),
        button("secondary", "Export course", () => exportSet(), icon("upload"), "Export course")
      ),
      g.has_code &&
        button(
          "secondary",
          "Export with exercises",
          () => exportSet(true),
          icon("code"),
          "Export with exercises"
        ),
      para(
        "small muted",
        "Export includes the prompts and answers. Your practice history and notes stay here." +
          (g.has_code
            ? " Export with exercises includes the starter files, checks and solutions for attached programs."
            : "")
      )
    )
  );
}
async function showTopics(key) {
  return exclusive("Loading topics…", async () => {
    const data = await api("topics?goal=" + encodeURIComponent(key));
    state.page = "topics";
    state.key = null;
    state.session = null;
    setLocation(null);
    const inv = data.inventory;
    const names = new Map(data.topics.map((t) => [t.id, t.title]));
    const practice = (id) => enter(key, "new", { ...state.options, mode: "extra", topic: id });
    const line = (t) => {
      const locked = t.requires.length > 0;
      const detail = locked
        ? "First practice " + t.requires.map((k) => names.get(k)).join(", ")
        : inv.needs_practice.includes(t.id)
          ? "Needs a checked exercise"
          : inv.needs_variant.includes(t.id)
            ? "Ready for a fresh problem"
            : t.due
              ? plural(t.due, "review") + " due"
              : t.new
                ? t.new + " available"
                : t.next_due
                  ? "Review " + when(t.next_due, data.today)
                  : t.anki
                    ? plural(t.anki, "review") + " in Anki"
                    : "No reviews due";
      const status = locked
        ? "Locked"
        : t.demonstrated
          ? "Demonstrated"
          : t.attempts
            ? "In progress"
            : "Available";
      const body = div(
        "topic-copy",
        h("strong", {}, t.title),
        para("muted small", detail),
        para(
          "small muted",
          plural(t.activities, "activity", "activities"),
          " · ",
          plural(t.attempts, "attempt"),
          t.checkpoints && t.attempts
            ? " · " + t.completed + " of " + t.checkpoints + " checks passed"
            : "",
          t.starred ? " · " + t.starred + " starred" : ""
        )
      );
      const badge = text(
        "badge " + (locked ? "skipped" : t.demonstrated ? "correct" : t.attempts ? "assisted" : "read"),
        status
      );
      const start =
        !locked &&
        !data.in_progress &&
        button("link", "Practice " + t.title, () => practice(t.id), "Practice", icon("arrow", 16));
      return div("topic-entry", body, div("topic-action", badge, start));
    };
    const query = h("input", {
      type: "search",
      "aria-label": "Find a topic",
      placeholder: "Find a topic",
    });
    const rows = div("topic-list");
    let limit = 40;
    function display() {
      const term = query.value.trim().toLowerCase();
      const matches = data.topics.filter(
        (t) => !term || t.title.toLowerCase().includes(term) || t.id.toLowerCase().includes(term)
      );
      rows.replaceChildren(...matches.slice(0, limit).map(line));
      if (!matches.length) rows.append(para("muted", "No topics match this search."));
      if (matches.length > limit)
        rows.append(
          button("link", "Show more topics", () => {
            limit += 40;
            display();
          })
        );
    }
    query.addEventListener("input", () => {
      limit = 40;
      display();
    });
    display();
    const format = new Intl.DateTimeFormat(undefined, {
      month: "short",
      day: "numeric",
      timeZone: "UTC",
    });
    function reviewSession(session) {
      const topics = new Map(data.topics.map((t) => [t.id, t]));
      const rows = session.results.map((r) => {
        const topic = topics.get(r.node);
        const again =
          topic &&
          !topic.requires.length &&
          !data.in_progress &&
          button(
            "link",
            "Practice " + topic.title,
            () => {
              d.close();
              return practice(r.node);
            },
            "Practice topic",
            icon("arrow", 15)
          );
        return div(
          "result-row",
          text("badge " + r.result, labels[r.result]),
          div("", h("strong", {}, r.title), r.title !== r.prompt && para("small muted", r.prompt), again)
        );
      });
      const d = dialog(
        "Session on " + format.format(new Date(86400000 * session.day)),
        div(
          "history-items",
          para(
            "muted",
            data.in_progress
              ? "Finish your current session to practice another topic."
              : "Practice opens a new session on that topic. Your previous results stay here."
          ),
          ...rows
        )
      );
    }
    const recent = data.recent.map((r) =>
      div(
        "recent",
        div(
          "spread",
          h("strong", {}, format.format(new Date(86400000 * r.day))),
          text("muted small", r.elapsed ? clock(r.elapsed) : estimate(r.estimated) + " est.")
        ),
        para("small", plural(r.activities, "activity", "activities"), " · ", r.correct, " correct"),
        para(
          "muted small",
          r.self_rated,
          " self-rated · ",
          r.missed,
          " missed · ",
          r.assisted,
          " assisted"
        ),
        r.results?.length > 0 &&
          button("link", "View activities", () => reviewSession(r), "View activities", icon("arrow", 15))
      )
    );
    const head = div(
      "topic-intro",
      button("plain back", "All sets", () => leave(), icon("back", 17), "All sets"),
      text("eyebrow", "Topics & progress"),
      title(1, data.target),
      para(
        "intro",
        data.in_progress
          ? "Finish the current session before starting a focused one."
          : "Choose a topic to practice it on its own, including familiar questions."
      )
    );
    const topics = div(
      "paper topics",
      div("spread", title(2, "Topics"), data.topics.length > 5 && query),
      rows
    );
    const side = div(
      "paper next-up",
      text("eyebrow", "This set"),
      title(2, inv.demonstrated + " of " + inv.topics + " demonstrated"),
      h("progress", { max: inv.topics, value: inv.demonstrated, "aria-label": "Demonstrated topics" }),
      para("muted small", inv.due + " due · " + inv.new + " available · " + inv.blocked + " locked"),
      button("primary", data.in_progress ? "Resume session" : "Study whole set", () =>
        enter(key, data.in_progress ? "open" : "new")
      ),
      button("secondary", "Course health", () => showAgenda(key)),
      text("eyebrow", "Recent sessions"),
      recent.length ? recent : para("muted small", "Your first recap will appear here.")
    );
    document.title = data.target + " · Topics & progress";
    show(
      libraryHeader("library"),
      div("wrap", head),
      div("wrap study-layout topic-layout", topics, side)
    );
  });
}
function renderLibrary() {
  state.page = "library";
  const due = (g) =>
    g.deadline_day != null && g.inventory?.demonstrated < g.inventory?.topics
      ? g.deadline_day
      : Infinity;
  const lib = state.library,
    archived = lib.goals.filter((g) => g.archived),
    goals = lib.goals
      .filter((g) => !g.archived)
      .sort(
        (a, b) =>
          Number(!!b.in_progress) - Number(!!a.in_progress) ||
          due(a) - due(b) ||
          (b.last?.day || 0) - (a.last?.day || 0)
      );
  const total = goals.reduce((n, g) => n + (g.inventory?.due || 0), 0);
  const intro = goals.length
    ? total
      ? plural(total, "review") + " due across your sets."
      : "Pick up where you left off or start something new."
    : "Try a guided session or bring your own material.";
  const main = h(
    "section",
    { class: "wrap home" },
    div(
      "hero",
      div(
        "",
        text(
          "eyebrow date",
          new Intl.DateTimeFormat(undefined, { weekday: "long", month: "long", day: "numeric" }).format(
            new Date()
          )
        ),
        title(1, goals.length ? "Your study sets" : "What are we studying?"),
        para("intro", intro)
      ),
      button("primary new", "New study set", () => createDialog(), icon("plus", 19), "New study set")
    )
  );
  const strip = div(
    "section-bar",
    title(2, goals.length ? "Your library" : "Starter sessions"),
    planButton()
  );
  main.append(strip);
  if (goals.length) {
    main.append(div("goal-list", goals.map(goalRow)));
    const details = h(
      "details",
      { class: "samples" },
      h("summary", {}, title(2, "Starter sessions"), icon("down")),
      para("small muted", "Each starter opens a fresh copy. You can resume an existing set above.")
    );
    details.open = goals.length < 4;
    details.append(div("starter-grid", lib.samples.map(starter)));
    main.append(details);
  } else main.append(div("starter-grid", lib.samples.map(starter)));
  main.append(
    div(
      "import-row",
      icon("notes", 22),
      div(
        "",
        h("strong", {}, "Already have notes?"),
        para("muted", "Paste questions and answers or import a course file.")
      ),
      button(
        "link",
        "Import material",
        () => createDialog("pairs"),
        "Import material",
        icon("arrow", 16)
      )
    )
  );
  if (archived.length)
    main.append(
      h(
        "details",
        { class: "samples archive-group" },
        h("summary", {}, title(2, "Archived sets (" + archived.length + ")"), icon("down")),
        ...archived.map((g) =>
          div(
            "topic-entry",
            h("strong", {}, g.target),
            button("link", "Manage " + g.target, () => editSet(g), "Manage", icon("settings", 16))
          )
        )
      )
    );
  if (lib.has_trash) main.append(button("link subdued trash-link", "Local Trash", trashDialog));
  show(libraryHeader("library"), main);
}

async function renderNotebook() {
  state.page = "notebook";
  const groups = state.library.goals.filter((g) => g.has_notebook);
  const content = await Promise.all(
    groups.map(async (g) => {
      const notes = await api("notes?goal=" + encodeURIComponent(g.key));
      const save = () => {
        const blocks = notes.map((n) =>
          [(n.starred ? "★ " : "") + (n.prompt || n.item), n.note].filter(Boolean).join("\n")
        );
        downloadText(g.name + "-notes.txt", [g.target, ...blocks].join("\n\n") + "\n");
      };
      const rows = notes.map((n) =>
        div(
          "note-row",
          n.starred ? icon("star", 18, true) : icon("edit"),
          div(
            "",
            h("strong", {}, n.prompt || n.item),
            n.archived && para("small muted", "Archived prompt"),
            n.note && para("pre", n.note)
          )
        )
      );
      const section = h(
        "section",
        { class: "note-group" },
        div(
          "section-bar",
          title(2, g.target),
          div(
            "note-tools",
            tool("download", "Download notes for " + g.target, save),
            button("link", "Open " + g.target, () => enter(g.key), "Open set", icon("arrow", 16))
          )
        ),
        ...rows
      );
      const matches = notes.map((n) =>
        [g.target, n.prompt || n.item, n.note].join("\n").normalize().toLowerCase()
      );
      return { section, rows, matches };
    })
  );
  const main = h(
    "section",
    { class: "wrap home notebook" },
    div(
      "hero",
      div(
        "",
        title(1, "Notebook"),
        para("intro", "Your private notes and starred questions, grouped by set.")
      )
    )
  );
  if (content.length) {
    const search = h("input", {
      type: "search",
      "aria-label": "Search notebook",
      placeholder: "Find a set, prompt or note",
    });
    const empty = para("muted", "No notes match this search.");
    empty.hidden = true;
    search.addEventListener("input", () => {
      const term = search.value.trim().normalize().toLowerCase();
      for (const group of content) {
        group.rows.forEach((row, i) => {
          row.hidden = !group.matches[i].includes(term);
        });
        group.section.hidden = group.rows.every((row) => row.hidden);
      }
      empty.hidden = content.some((g) => !g.section.hidden);
    });
    main.append(search, empty, ...content.map((g) => g.section));
  } else
    main.append(
      div(
        "empty",
        icon("notes", 34),
        title(2, "Your first note goes here"),
        para("muted", "Use the notepad or star a prompt during a session."),
        button("primary", "Browse study sets", () => leave())
      )
    );
  show(libraryHeader("notebook"), main);
}
