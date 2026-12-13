const kinds = {
  lesson: "Worked example",
  recall: "Recall",
  fluency: "Fluency drill",
  choice: "Multiple choice",
  number: "Calculation",
  sequence: "Put in order",
  self: "Self-assessment",
  code: "Code challenge",
};
const labels = {
  read: "Read",
  correct: "Correct",
  self_rated: "Self-rated",
  missed: "Needs review",
  skipped: "Skipped",
  assisted: "With help",
  diagnostic: "Diagnostic",
};
function studyHeader(s, done) {
  const activity = done
    ? null
    : div(
        "session-actions",
        text(
          "save-state",
          text("dot"),
          h("span", { id: "save-status", "aria-live": "polite" }, "Saved")
        ),
        button(
          "time-btn",
          "Pause session",
          pause,
          icon("pause", 15),
          h("span", { id: "clock" }, clock(elapsed()))
        ),
        button("secondary small-btn", "Finish", finish)
      );
  return h(
    "header",
    { class: "topbar" },
    div(
      "wrap bar study-bar",
      button("plain back", "All sets", () => leave(), icon("back", 18), "All sets"),
      h("strong", { class: "course-name" }, s.target),
      activity || wordmark()
    )
  );
}
function noteArea(s) {
  const note = h(
    "textarea",
    {
      id: "note",
      rows: 5,
      placeholder: "Jot down a connection, question or mistake…",
      oninput: (e) => edit("note", e.target.value),
    },
    s.note || ""
  );
  return div(
    "notepad",
    h("label", { for: "note" }, icon("edit", 16), "My notes"),
    note,
    para("small muted", "Saved in your notebook.")
  );
}
function sidebar(s) {
  const c = s.summary;
  const done = c.activities;
  const total = s.options.size;
  return h(
    "aside",
    { class: "sidebar" },
    div(
      "session-plan",
      div("spread", h("strong", {}, "This session"), text("small muted", modes[s.options.mode])),
      s.focused_topic && para("small muted", "Focused on ", s.focused_topic),
      div("measure", text("", h("b", {}, done), " / " + total), text("small muted", "activity limit")),
      h("progress", { max: total, value: done, "aria-label": "Completed activities" }),
      div("side-line", icon("clock", 16), s.options.minutes + " min plan"),
      div("side-line", icon("check", 16), c.correct + " checked · " + c.self_rated + " self-rated"),
      div("side-line", icon("repeat", 16), c.missed + c.assisted + " missed or assisted")
    ),
    noteArea(s)
  );
}
function starButton(s) {
  const b = tool("star", "Star for review", () => {
    const active = b.getAttribute("aria-pressed") !== "true";
    b.setAttribute("aria-pressed", String(active));
    edit("starred", active);
  });
  b.classList.add("star");
  b.setAttribute("aria-pressed", String(s.starred));
  return b;
}
function hintBlock(p) {
  if (p.hint)
    return div(
      "callout hint",
      icon("hint"),
      div("", h("strong", {}, "Hint"), para("pre", ...richText(p.hint)))
    );
  if (!state.session.actions.includes("hint")) return null;
  const b = button("link hint-link", "Show hint", () => act("hint"), icon("hint", 17), "Show hint");
  b.title = "Records a supported attempt. Try again independently later.";
  return b;
}
function promptHeader(s) {
  const p = s.prompt;
  return div(
    "question-header",
    div(
      "spread",
      div("type-line", text("tag " + p.kind, kinds[p.kind]), text("small muted", estimate(p.seconds))),
      starButton(s)
    ),
    p.title !== p.prompt && text("eyebrow subject", p.title),
    h("h1", { class: "prompt", dir: "auto" }, ...richText(p.prompt))
  );
}
function lesson(s) {
  return div("lesson-body", ...richText(s.prompt.body, true));
}
function choices(p, draft) {
  const list = h("fieldset", { class: "choices", "aria-label": "Choose one answer" });
  p.choices.forEach((choice, i) => {
    const radio = h("input", {
      type: "radio",
      name: "choice",
      value: choice,
      checked: draft === choice,
      onchange: () => edit("draft", choice),
    });
    list.append(
      h(
        "label",
        { class: "option" },
        radio,
        text("key", i + 1),
        text("option-copy", choice),
        icon("check", 18)
      )
    );
  });
  return { element: list, value: () => list.querySelector(":checked")?.value || "" };
}
function sequence(p, draft) {
  const pile = div("pieces"),
    line = div("arranged"),
    picked = [];
  function refresh() {
    pile.replaceChildren(
      ...p.parts.map((part, i) => {
        const b = button(
          "piece",
          part,
          () => {
            picked.push(i);
            sync();
          },
          part
        );
        b.disabled = picked.includes(i);
        return b;
      })
    );
    line.replaceChildren(
      ...picked.map((index, i) =>
        button(
          "piece placed",
          "Remove " + p.parts[index],
          () => {
            picked.splice(i, 1);
            sync();
          },
          p.parts[index],
          icon("close", 13)
        )
      )
    );
    if (!picked.length) line.append(text("muted", "Select pieces to build your answer."));
  }
  const value = () => JSON.stringify(picked.map((i) => p.parts[i]));
  function sync() {
    edit("draft", value());
    refresh();
  }
  if (draft) {
    try {
      for (const token of JSON.parse(draft)) {
        const i = p.parts.findIndex((v, i) => v === token && !picked.includes(i));
        if (i >= 0) picked.push(i);
      }
    } catch {
      /* an incomplete terminal draft has no selected pieces */
    }
  }
  refresh();
  return {
    element: div(
      "sequence",
      line,
      pile,
      button("link", "Start over", () => {
        picked.length = 0;
        sync();
      })
    ),
    value: () => (picked.length === p.parts.length ? value() : ""),
  };
}
function drillTime(ms) {
  return (ms / 1000).toLocaleString(undefined, { maximumFractionDigits: 3 }) + " s";
}
function drillInfo(p) {
  return div(
    "drill-info",
    div(
      "spread",
      h("strong", {}, "Target " + drillTime(p.target_ms)),
      text("small", "Timed passes · " + (p.drill?.timed_correct || 0) + "/5")
    ),
    para("small muted", "Aim for 4 correct in 5 tries with a median at or below the target."),
    h("p", { id: "drill-status", class: "small", role: "status" })
  );
}
function stopDrill() {
  const status = $("drill-status");
  if (!status) return;
  delete status.dataset.start;
  status.textContent = "Untimed practice. Answer and continue for a fresh round.";
}
function startDrill(p) {
  const status = $("drill-status");
  if (!status) return;
  if (document.hidden || !p.timed_start) return stopDrill();
  status.textContent = "Timing this answer";
  status.dataset.start = String(performance.now());
  $("answer").addEventListener("paste", stopDrill);
  $("answer").addEventListener("drop", stopDrill);
}
function answerField(s) {
  const p = s.prompt;
  if (p.kind === "choice") return choices(p, s.draft);
  if (p.kind === "sequence") return sequence(p, s.draft);
  const multi = p.kind === "self";
  const a = h(multi ? "textarea" : "input", {
    id: "answer",
    rows: multi ? 5 : null,
    type: multi ? null : "text",
    value: s.draft,
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    dir: "auto",
    placeholder: multi
      ? "Write your response or describe what you did…"
      : p.kind === "number"
        ? "Enter a number"
        : "Type your answer",
    "aria-label": "Your answer",
    oninput: (e) => edit("draft", e.target.value),
  });
  return {
    element: div(
      "answer-area",
      div("answer-wrap", a, p.unit && text("unit", p.unit)),
      p.spelling_check && h("p", { class: "small spelling", role: "status" }, p.spelling_check),
      p.case_sensitive && para("small muted", "Capitalization matters.")
    ),
    value: () => a.value,
  };
}
function primary(label, fn, which = "arrow") {
  const b = button("primary", label, fn, label, icon(which, 17));
  b.id = "primary-action";
  return b;
}
function skip() {
  return button("link subdued", "Skip", () => act("skip"), "Skip", icon("skip", 15));
}
function question(s) {
  const p = s.prompt;
  if (p.kind === "lesson")
    return div(
      "activity",
      lesson(s),
      div(
        "actions",
        skip(),
        primary("Continue", () => act("continue"))
      )
    );
  const field = answerField(s);
  const check = () => {
    const answer = field.value();
    if (!answer.trim()) {
      notify(
        new Error(
          p.kind === "sequence" ? "Use every piece before checking." : "Enter or select an answer first."
        )
      );
      return;
    }
    const start = $("drill-status")?.dataset.start;
    if (start && !document.hidden) {
      const ms = Math.max(1, Math.round(performance.now() - Number(start)));
      if (ms <= 86400000)
        return act("answer", { answer, edits: { response_ms: ms, elapsed: elapsed() } });
    }
    return act("answer", { answer });
  };
  const label = p.kind === "self" ? "Compare with rubric" : "Check answer";
  const reveal = button(
    "link subdued",
    "Show answer",
    () => act("reveal"),
    p.kind === "self" ? "Show rubric" : "Show answer"
  );
  reveal.title = "Show the answer now and mark this for review.";
  return div(
    "activity",
    p.kind === "fluency" && drillInfo(p),
    field.element,
    div("support-line", hintBlock(p), reveal),
    div("actions", skip(), primary(label, check, "check"))
  );
}
function model(p) {
  const rows = [];
  if (p.rubric)
    rows.push(
      h("strong", {}, "Check your response"),
      h("ul", { class: "rubric" }, ...p.rubric.map((r) => h("li", {}, ...richText(r))))
    );
  if (p.answer_key)
    rows.push(
      text("eyebrow", p.rubric ? "Model response" : "Answer"),
      para("pre model-answer", p.answer_key)
    );
  if (p.explanation) rows.push(para("pre explanation", ...richText(p.explanation)));
  return div("model", ...rows);
}
function given(s) {
  if (!s.draft) return null;
  let answer = s.draft;
  if (s.prompt.kind === "sequence") {
    try {
      answer = JSON.parse(s.draft).join(s.prompt.separator);
    } catch {
      /* plain text */
    }
  }
  return div("given", text("eyebrow", "Your response"), para("pre", answer));
}
function rating(s) {
  const rate = (value, label, detail) =>
    button(
      "rate " + value,
      label,
      () => act("rate", { rating: value }),
      h("strong", {}, label),
      text("small", detail)
    );
  return div(
    "activity",
    given(s),
    model(s.prompt),
    s.prompt.diagnostic &&
      para("muted small", "This is a diagnostic. Your skill still needs a checked performance."),
    h("strong", {}, "How did you do?"),
    div(
      "ratings",
      rate("again", "Again", "I missed it"),
      rate("hard", "Hard", "I got part of it"),
      rate("good", "Good", "I met the criteria"),
      rate("easy", "Easy", "It felt effortless")
    ),
    div("support-line", skip())
  );
}
function feedback(s) {
  const c = s.credit,
    p = s.prompt;
  const kind = s.result.result;
  const positive = ["correct", "self_rated"].includes(kind);
  let sub = c.due_day != null ? "Review " + when(c.due_day, s.today) + "." : "";
  if (positive && p.anki_review) sub = "Anki handles the next review.";
  if (kind === "assisted")
    sub =
      p.kind === "code"
        ? p.code?.guidance === "blank"
          ? "Try from a fresh workspace next session."
          : "Try a new problem with less guidance next."
        : "Try again independently before moving on.";
  else if (kind === "diagnostic")
    sub = c.demonstrated
      ? "Your previous performance still stands."
      : "A checked performance is still needed for this skill.";
  else if (kind === "missed") sub = "Marked for another try.";
  if (c.drill) {
    const d = c.drill;
    const attempt = d.response_ms == null ? "Untimed" : drillTime(d.response_ms);
    const median = d.median_ms == null ? "" : " · Median " + drillTime(d.median_ms);
    sub =
      attempt +
      median +
      " · Target " +
      drillTime(d.target_ms) +
      ". " +
      (d.fluent
        ? "Fluent. Retired from regular practice."
        : d.timed_correct +
          " correct timed answers in " +
          plural(d.samples, "try", "tries") +
          ". Keep practicing.");
  }
  if (positive && p.checkpoints && !c.demonstrated)
    sub = p.checkpoints.completed + " of " + p.checkpoints.total + " checks passed. " + sub;
  if (!c.counted) sub = "Already recorded. This submission carries no extra credit.";
  const head =
    kind === "self_rated"
      ? c.rating === "easy"
        ? "Self-rated · Easy"
        : "Self-rated · Good"
      : kind === "assisted"
        ? "Correct with help"
        : labels[kind];
  const card = div(
    "callout result " + (positive ? "positive" : "practice"),
    icon(positive ? "check" : "repeat", 22),
    div("", h("strong", {}, head), para("small", sub))
  );
  const more = p.kind === "code" ? null : given(s);
  return div(
    "activity feedback",
    card,
    more,
    model(p),
    div(
      "actions",
      s.actions.includes("retry")
        ? button("secondary", "Revise code", () => act("retry"), icon("edit", 15), "Revise code")
        : null,
      primary("Continue", () => act("continue"))
    )
  );
}

function renderStudy() {
  const s = state.session;
  document.title = s.target + " · Benkyou";
  state.page = s.phase === "summary" ? "summary" : "session";
  if (s.phase === "summary") return renderSummary(s);
  if (s.phase === "changed")
    return show(
      studyHeader(s, false),
      div(
        "wrap changed",
        title(2, "This step has changed"),
        para("", s.message),
        s.draft && para("muted", "Copy your previous draft before finishing."),
        s.draft && para("pre passage", s.draft),
        primary("Finish session", () => act("finish"))
      )
    );
  const p = s.prompt;
  if (p.kind === "code") return renderCode(s);
  const content = { question, rating, feedback }[s.phase](s);
  const card = h(
    "article",
    { class: "paper" },
    promptHeader(s),
    content,
    p.source && para("small source", "Source · ", p.source)
  );
  show(
    studyHeader(s, false),
    div("wrap study-layout", div("column", card, para("small reason", p.reason)), sidebar(s))
  );
  if (p.kind === "fluency" && s.phase === "question") startDrill(p);
}

window.addEventListener("keydown", (e) => {
  if (
    e.isComposing ||
    e.keyCode === 229 ||
    state.composing ||
    state.busy ||
    document.querySelector("dialog[open]") ||
    state.page !== "session"
  )
    return;
  if (e.key === "Escape") {
    e.preventDefault();
    pause();
    return;
  }
  const tag = e.target.tagName,
    mod = e.ctrlKey || e.metaKey;
  if (mod && e.key.toLowerCase() === "s") {
    e.preventDefault();
    flush().catch(notify);
    return;
  }
  if (
    e.key === "Enter" &&
    (mod ||
      (e.target.id === "answer" && tag === "INPUT") ||
      e.target.name === "choice" ||
      (tag === "BODY" && !e.shiftKey))
  ) {
    const b = $("primary-action");
    if (b && !b.disabled) {
      e.preventDefault();
      b.click();
    }
  }
  if (!mod && !e.altKey && /^[1-9]$/.test(e.key) && !["TEXTAREA", "INPUT"].includes(tag)) {
    const radio = document.querySelectorAll('input[name="choice"]')[Number(e.key) - 1];
    if (radio) {
      e.preventDefault();
      radio.click();
    }
  }
});
