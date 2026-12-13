function codeEditor(s) {
  const p = s.prompt;
  const files = p.code.files.filter((f) => f.content != null);
  const footer = div(
    "editor-foot",
    text("small", p.code.backend + " · " + p.code.guidance),
    s.phase === "question" &&
      div(
        "execute",
        s.actions.includes("run") && button("run-btn", "Run", () => act("run"), icon("play", 15), "Run"),
        primary(
          "Submit",
          () => {
            state.focus = false;
            return act("submit");
          },
          "check"
        )
      )
  );
  if (!files.length)
    return div(
      "editor",
      div(
        "external-editor",
        h("strong", {}, "Work in your own editor"),
        para(
          "",
          "This task has no editable text files yet. Create the requested files in this folder, then reload or submit your work."
        ),
        para("pre", p.code.workspace),
        button("run-btn", "Reload files", () => act("save"), icon("repeat", 16), "Reload files")
      ),
      footer
    );
  const nav = div("file-tabs");
  const area = h("textarea", {
    id: "editor",
    "aria-label": "Code editor",
    wrap: "off",
    spellcheck: "false",
    autocorrect: "off",
    autocapitalize: "off",
    autocomplete: "off",
    readonly: s.phase !== "question",
  });
  const numbers = h("pre", { "aria-hidden": "true", class: "line-numbers" });
  const areaWrap = div("editor-wrap", numbers, area);
  const updateNumbers = () => {
    const count = area.value.split("\n").length;
    if (Number(numbers.dataset.lines) !== count) {
      numbers.textContent = Array.from({ length: count }, (_, i) => i + 1).join("\n");
      numbers.dataset.lines = String(count);
    }
    numbers.scrollTop = area.scrollTop;
  };
  let index;
  const key = p.code.workspace;
  if (state.editorPosition?.key !== key) state.editorPosition = { key, files: new Map() };
  const positions = state.editorPosition.files;
  function remember() {
    if (index != null)
      positions.set(files[index].path, {
        start: area.selectionStart,
        end: area.selectionEnd,
        x: area.scrollLeft,
        y: area.scrollTop,
      });
  }
  function pick(i) {
    remember();
    index = i;
    const file = files[i];
    const pos = positions.get(file.path);
    area.value = file.content;
    area.setSelectionRange(pos?.start || 0, pos?.end || 0);
    if (pos)
      requestAnimationFrame(() => {
        if (index === i && area.isConnected) {
          area.scrollTop = pos.y;
          area.scrollLeft = pos.x;
        }
      });
    updateNumbers();
    [...nav.children].forEach((t, j) => t.setAttribute("aria-pressed", String(i === j)));
    state.codeTab = { id: p.id, path: file.path };
  }
  files.forEach((f, i) => nav.append(button("file-tab", f.path, () => pick(i))));
  area.addEventListener("scroll", () => {
    numbers.scrollTop = area.scrollTop;
  });
  area.addEventListener("blur", remember);
  area.addEventListener("keydown", remember);
  area.addEventListener("input", () => {
    const file = files[index];
    file.content = area.value;
    edit("files", { [file.path]: area.value });
    updateNumbers();
  });
  area.addEventListener("keydown", (e) => {
    if (area.readOnly || e.isComposing || e.keyCode === 229) return;
    if (e.key === "Tab" && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      area.setRangeText("    ", area.selectionStart, area.selectionEnd, "end");
      area.dispatchEvent(new Event("input"));
    } else if (e.key === "Enter" && !e.shiftKey && !e.ctrlKey && !e.metaKey) {
      const line = area.value.slice(0, area.selectionStart).split("\n").pop();
      const indent = line.match(/^\s*/)[0] + (line.endsWith(":") ? "    " : "");
      if (indent) {
        e.preventDefault();
        area.setRangeText("\n" + indent, area.selectionStart, area.selectionEnd, "end");
        area.dispatchEvent(new Event("input"));
        const row = area.value.slice(0, area.selectionStart).split("\n").length;
        const y = row * parseFloat(getComputedStyle(area).lineHeight) + 20;
        if (y > area.clientHeight + area.scrollTop) area.scrollTop = y - area.clientHeight;
      }
    }
  });
  const prior = files.findIndex((f) => state.codeTab?.id === p.id && state.codeTab?.path === f.path);
  pick(Math.max(0, prior));
  const focus = tool(state.focus ? "shrink" : "expand", "Toggle editor focus", () => {
    state.focus = !state.focus;
    document.querySelector(".code-layout").classList.toggle("focused", state.focus);
    focus.replaceChildren(icon(state.focus ? "shrink" : "expand"));
    area.focus();
  });
  const download = tool("download", "Download current file", () =>
    downloadText(files[index].path.split("/").pop(), area.value)
  );
  return div("editor", div("code-head", nav, div("code-tools", download, focus)), areaWrap, footer);
}
function output(s) {
  const o = s.output;
  if (!o)
    return div(
      "console",
      text("eyebrow", "Output"),
      para(
        "small muted",
        s.prompt.code.can_run
          ? "Run tries the visible examples. Submit records the checker’s result."
          : "Submit to check your work."
      )
    );
  const lines = o.verdict
    ? [o.reward?.detail, o.stderr]
    : [o.stdout, o.stderr, o.truncated ? "Output truncated." : null];
  const label = o.verdict ? o.verdict : o.timed_out ? "Time limit reached" : "Exit " + o.exit;
  return div(
    "console",
    div("spread", text("eyebrow", o.verdict ? "Checker" : "Example output"), text("small", label)),
    h("pre", {}, lines.filter(Boolean).join("\n") || "No output.")
  );
}
function renderCode(s) {
  const p = s.prompt;
  if (!p.code) {
    return show(
      studyHeader(s, false),
      div(
        "wrap study-layout",
        h(
          "article",
          { class: "paper" },
          promptHeader(s),
          title(2, "The code runner is unavailable"),
          para("pre", p.unavailable),
          para(
            "muted",
            "Your other activities still work. Skip this one or come back after setting up the runner."
          ),
          div(
            "actions",
            s.phase === "feedback" ? primary("Continue", () => act("continue")) : skip(),
            button("secondary", "Try again", () => enter(state.key))
          )
        ),
        sidebar(s)
      )
    );
  }
  const prompt = h(
    "article",
    { class: "paper problem" },
    promptHeader(s),
    para("pre", ...richText(p.code.instructions)),
    s.phase === "question" ? div("support-line", hintBlock(p), skip()) : feedback(s),
    h(
      "details",
      { class: "technical" },
      h("summary", {}, "Workspace location"),
      para("pre small muted", p.code.workspace)
    )
  );
  const editor = div("code-column", codeEditor(s), output(s));
  show(
    studyHeader(s, false),
    div(
      "wrap code-layout" + (state.focus ? " focused" : ""),
      div("problem-col", prompt, noteArea(s)),
      editor
    )
  );
}

function practiceBrief(brief) {
  const content = JSON.stringify(brief, null, 2);
  const area = h("textarea", {
    readonly: true,
    rows: 7,
    spellcheck: "false",
    "aria-label": "Practice brief",
    value: content,
  });
  const copy = button("primary", "Copy brief", async () => {
    try {
      await navigator.clipboard.writeText(content);
      copy.textContent = "Copied";
    } catch {
      area.focus();
      area.select();
      copy.textContent = "Selected · use Copy";
    }
  });
  const save = button("secondary", "Download JSON", () =>
    downloadText("practice-brief.json", content + "\n", "application/json")
  );
  dialog(
    "Plan more practice",
    div(
      "stack",
      h("strong", {}, brief.node.title),
      para("", brief.request),
      para(
        "muted",
        "Share this brief with a tutor or coding agent to create new activities for this set. It includes prompts and the latest result for this topic. Your answers, code and notes stay private."
      ),
      area,
      para("small muted", "You decide who sees this. Nothing is sent from the study room."),
      div("footer", save, copy)
    )
  );
}

function renderSummary(s) {
  const c = s.summary,
    inv = s.inventory;
  const needsExercise = inv.needs_practice.length + inv.needs_variant.length > 0;
  const emptyTitle =
    s.options.mode === "review"
      ? "No reviews due"
      : needsExercise
        ? "Ready for a new problem"
        : s.stop === "finished"
          ? "Session ended"
          : "You’re caught up";
  const stop = {
    caught_up: "Available work complete",
    time_budget: "Time target reached",
    activity_limit: "Activity limit reached",
    finished: "Finished early",
    material_changed: "Material updated",
  };
  const tally = (n, label) => div("total", h("b", {}, n), text("muted", label));
  const begin = (label, mode, style = "primary") =>
    button(
      style,
      label,
      () => enter(state.key, "new", { ...s.options, topic: undefined, mode }),
      label,
      icon("arrow", 16)
    );
  const recap = div(
    "paper recap",
    text("eyebrow", stop[s.stop] || "Session complete"),
    title(1, c.activities ? "Session complete" : emptyTitle),
    s.focused_topic &&
      para("small muted", "Focused on ", s.focused_topic, " · Next steps apply to the full set."),
    para("intro", s.suggestion),
    div(
      "totals",
      tally(c.correct, "Checked correct"),
      tally(c.self_rated, "Self-rated good"),
      tally(c.assisted, "With help"),
      tally(c.missed, "Missed")
    ),
    para(
      "muted small",
      plural(c.activities, "activity", "activities") +
        " · " +
        c.read +
        " read · " +
        c.skipped +
        " skipped" +
        (c.revisions ? " · " + plural(c.revisions, "revision") : "") +
        (c.diagnostic ? " · " + c.diagnostic + " diagnostic" : "") +
        (c.elapsed ? " · " + clock(c.elapsed) + " elapsed" : "")
    ),
    div(
      "summary-actions",
      (inv.due > 0 || inv.starred > 0) && begin(inv.due ? "Review now" : "Review starred", "review"),
      inv.new > 0 && begin("Study more", "mix", inv.due > 0 || inv.starred > 0 ? "secondary" : "primary"),
      !inv.new && !inv.due && begin("Extra practice", "extra", inv.starred ? "secondary" : "primary"),
      button("link", "Back to library", () => leave(), "Back to library", icon("arrow", 16))
    )
  );
  const side = div(
    "paper next-up",
    text("eyebrow", "Up next"),
    title(
      2,
      inv.due
        ? "Due today"
        : inv.next_due
          ? "Review " + when(inv.next_due, s.today)
          : inv.new
            ? "More to learn"
            : needsExercise
              ? "New problem needed"
              : "All clear"
    ),
    para("muted", inv.demonstrated + " of " + inv.topics + " topics demonstrated."),
    h("progress", { max: inv.topics, value: inv.demonstrated, "aria-label": "Demonstrated topics" }),
    para("small muted", inv.due + " due · " + inv.new + " available · " + inv.blocked + " locked"),
    inv.anki > 0 && para("small muted", plural(inv.anki, "review") + " in Anki"),
    inv.needs_practice.length > 0 &&
      para("small", "Add a checked exercise for " + inv.needs_practice.join(", ") + "."),
    inv.needs_variant.length > 0 &&
      para("small", "Ask for a fresh problem on " + inv.needs_variant.join(", ") + "."),
    button(
      "link",
      "Topics & progress",
      () => showTopics(state.key),
      icon("layers", 16),
      "Topics & progress"
    ),
    s.follow_up &&
      button(
        "secondary",
        "Plan more practice",
        () => practiceBrief(s.follow_up),
        icon("plus", 16),
        "Plan more practice"
      ),
    s.notes.length > 0 &&
      button("link", "Open notebook", () => leave("notebook"), icon("notes"), "Open notebook")
  );
  const row = (r) =>
    div(
      "result-row",
      text("badge " + r.result, labels[r.result]),
      div("", h("strong", {}, r.title), para("small muted", r.prompt)),
      text("small muted", r.due_day != null ? when(r.due_day, s.today) : "")
    );
  const history = s.results.length
    ? h(
        "details",
        { class: "result-list" },
        h("summary", {}, "All activities", icon("down")),
        ...s.results.map(row)
      )
    : null;
  show(
    studyHeader(s, true),
    div(
      "wrap study-layout",
      div(
        "column",
        recap,
        s.revisit.length > 0 && div("revisit", title(2, "Worth another look"), ...s.revisit.map(row)),
        history
      ),
      side
    )
  );
}
boot();
