// Placement is optional and can be left after any question. A typed
// response is scratch space. Send only the learner's explicit judgement.
async function openPlacement(key, resume = false) {
  return exclusive("Finding your starting point…", async () => {
    const data = await api("placement?goal=" + encodeURIComponent(key));
    placementPage(key, data, resume || data.started ? "question" : "triage");
  });
}

function placementPage(key, data, stage) {
  if (data.in_progress) throw new Error("Finish the current session before starting a placement check.");
  if (!data.question) stage = "report";
  state.page = "placement";
  state.session = null;
  state.key = null;
  setLocation((stage === "triage" ? "place/" : "check/") + key);
  const send = (payload) =>
    exclusive("Updating your starting point…", async () => {
      const next = await api("placement?goal=" + encodeURIComponent(key), {
        revision: data.revision,
        ...payload,
      });
      placementPage(key, next, "question");
    });
  const names = new Map(data.topics.map((n) => [n.id, n.title]));
  const topicList = (heading, ids, fallback) =>
    div(
      "stack compact",
      title(3, heading),
      ids.length
        ? h("ul", { class: "frontier" }, ...ids.map((id) => h("li", {}, names.get(id))))
        : para("small muted", fallback)
    );
  const study = (mode = "mix") => enter(key, "new", { ...state.options, mode });
  const total = data.topics.length;
  const summary = div(
    "paper stack settings-card placement-summary",
    text("eyebrow", "Starting point"),
    title(2, data.demonstrated + " of " + total + " ready"),
    h("progress", { value: data.demonstrated, max: total, "aria-label": "Topics ready" }),
    para(
      "muted small",
      data.known +
        " assessed or demonstrated · " +
        data.unknown +
        " to learn · " +
        data.remaining +
        " undecided"
    ),
    para("small", "A knowledge check can skip familiar material. Skills still need a performance."),
    stage !== "report" &&
      button("secondary", "See my starting point", () => placementPage(key, data, "report"))
  );
  let body;
  if (stage === "triage") {
    const rows = [];
    const choices = data.topics
      .filter((t) => t.status === "open")
      .map((topic) => {
        const pick = listField(topic.title, [
          ["maybe", "Unsure"],
          ["known", "Familiar"],
          ["unknown", "New to me"],
        ]);
        pick.wrapper.classList.add("claim");
        pick.input.setAttribute("aria-label", topic.title);
        rows.push({ id: topic.id, input: pick.input });
        return pick.wrapper;
      });
    const ids = (value) => rows.filter((r) => r.input.value === value).map((r) => r.id);
    const begin = () => {
      const known = ids("known"),
        unknown = ids("unknown");
      if (!known.length && !unknown.length) return placementPage(key, data, "question");
      return send({ action: "seed", known, unknown });
    };
    body = div(
      "paper stack",
      title(2, "What looks familiar?"),
      para(
        "muted",
        "Leave any topic undecided. Familiar topics still need a check. Choosing “New to me” puts that topic and the work that depends on it on your learning list."
      ),
      div("triage", ...choices),
      div(
        "spread placement-actions",
        button("link", "Skip sorting", () => placementPage(key, data, "question")),
        button("primary", "Begin check", begin, "Begin check", icon("arrow", 17))
      )
    );
  } else if (stage === "question") {
    const q = data.question;
    // Course authors can put the answer in a topic name.
    const subject = text("eyebrow subject", "From memory");
    const predict = listField("How do you expect to do?", [
      ["", "No prediction"],
      ["yes", "I expect to get it"],
      ["no", "I expect to miss it"],
    ]);
    const draft = field("Your response", {
      area: true,
      rows: 4,
      dir: "auto",
      placeholder: "Work here, on paper or aloud…",
      help: "Optional scratch space. This text stays in this tab and clears when you move on.",
    });
    const judge = (verdict) =>
      send({
        action: "record",
        node: q.node,
        verdict,
        prediction: predict.input.value ? predict.input.value === "yes" : null,
      });
    const controls = div("stack compact");
    const unsure = () => button("secondary", "I don’t know", () => judge("fail"));
    const compare = () =>
      exclusive("Loading the answer guide…", async () => {
        const { goals, answer } = await api("placement?goal=" + encodeURIComponent(key), {
          action: "compare",
          revision: data.revision,
          node: q.node,
        });
        predict.input.disabled = true;
        draft.input.readOnly = true;
        subject.textContent = q.title;
        const rubric = goals.length ? goals : ["I could explain the entire answer without help."];
        controls.replaceChildren(
          h("strong", {}, "Check your work"),
          ...(answer ? [div("callout probe-answer", ...richText(answer))] : []),
          h("ul", { class: "rubric" }, ...rubric.map((r) => h("li", {}, ...richText(r)))),
          para(
            "small muted",
            "Use your judgement. Only a complete, independent answer counts as a pass."
          ),
          div(
            "placement-actions mode-row",
            button("secondary", "Missed it", () => judge("fail")),
            button("secondary", "Partly", () => judge("partial")),
            button("primary", "I got it", () => judge("pass"))
          )
        );
      });
    controls.append(
      div("spread placement-actions", unsure(), button("primary", "Check myself", compare))
    );
    body = div(
      "paper stack",
      div(
        "spread",
        subject,
        text("small muted", plural(data.asked, "probe") + " seen")
      ),
      q.reask &&
        para(
          "callout hint",
          "This conflicts with earlier answers. Try another example of the same idea before deciding."
        ),
      h("h2", { class: "probe", dir: "auto" }, ...richText(q.probe)),
      para(
        "small muted",
        "A pass also covers " +
          plural(q.ancestors, "earlier topic") +
          ". A miss identifies " +
          plural(q.descendants, "later topic") +
          " to work on."
      ),
      predict.wrapper,
      draft.wrapper,
      controls,
      button(
        "link subdued",
        "Question is unclear",
        () => judge("skip"),
        "Question is unclear · skip and flag it"
      )
    );
  } else {
    const finished = {
      complete: "All topics have an assessment.",
      exhausted: "You’ve reached the question limit. Continue with practice.",
      converged: "There are no more useful probes in this set.",
    }[data.stop];
    const caughtUp = data.demonstrated === total;
    body = div(
      "paper stack",
      title(2, caughtUp ? "You know this material" : "Where to start"),
      para(
        "muted",
        finished || "Your answers so far are saved. You can start studying or continue the check."
      ),
      topicList(
        "Ready to learn",
        data.ready_for.filter((id) => !data.needs_performance.includes(id)),
        "No other new topics are available right now."
      ),
      topicList(
        "What you can build on",
        data.can_do,
        "Practice the first topic to establish a starting point."
      ),
      data.needs_performance.length
        ? topicList("Still needs a performance", data.needs_performance)
        : null,
      data.skipped.length ? topicList("Questions to rewrite", data.skipped) : null,
      div(
        "spread placement-actions",
        data.question && button("link", "Continue check", () => placementPage(key, data, "question")),
        button(
          "primary",
          caughtUp ? "Extra practice" : "Start studying",
          () => study(caughtUp ? "extra" : "mix"),
          caughtUp ? "Extra practice" : "Start studying",
          icon("arrow", 17)
        )
      )
    );
  }
  show(
    libraryHeader("library"),
    div(
      "wrap topic-intro",
      button("plain back", "All sets", () => leave(), icon("back", 17), "All sets"),
      text("eyebrow", "Placement check"),
      title(1, data.target)
    ),
    div("wrap study-layout topic-layout placement", body, summary)
  );
  document.title = data.target + " · Placement";
}
