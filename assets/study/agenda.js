// A vocabulary import can have thousands of one-question topics. Only
// expand a few rows at a time. The downloaded brief still covers them all.
function agendaList(items, render, label) {
  const list = div("topic-list");
  let next = 0;
  function more() {
    expand.remove();
    const batch = items.slice(next, next + 30);
    list.append(...batch.map(render));
    next += batch.length;
    if (next < items.length) list.append(expand);
  }
  const expand = button("link", label, more);
  more();
  return list;
}

async function showAgenda(key) {
  return exclusive("Reviewing course progress…", async () => {
    const data = await api("agenda?goal=" + encodeURIComponent(key));
    state.page = "agenda";
    const { pace, calibration: cal, brief, bottlenecks } = data;
    const daily = pace.minutes_per_day;
    const light = daily === 1 && pace.minutes_left <= pace.days_until;
    const today =
      !data.in_progress && data.available && !light && daily > 0 ? Math.min(daily, 480) : null;
    const whenDue = !pace.deadline
      ? "Set a target date in Edit set to see a daily pace."
      : pace.days_until == null
        ? "Use a target date in YYYY-MM-DD format to estimate a daily pace."
        : pace.days_until < 0
          ? "Your target date has passed. Choose a new one in Edit set."
          : [
              light ? "Under 1 min per day through " : daily + " min per day through ",
              h("time", { dateTime: pace.deadline }, pace.deadline),
              ", including today.",
            ];
    const schedule = div(
      "paper stack compact settings-card",
      text("eyebrow", "Study pace"),
      title(2, pace.minutes_left + " min remaining"),
      para("", pace.minutes_left ? whenDue : "All topics demonstrated. Continue with reviews."),
      para(
        "muted small",
        "Estimate from unfinished topics. Review time is extra.",
        daily > 480 && " Split this across sessions or move the target date."
      ),
      today &&
        button("primary", "Study for " + today + " min", () =>
          enter(key, "new", { minutes: today, size: state.options.size, mode: "mix" })
        ),
      button("link", "Edit set", () => editSet({ key })),
      button("secondary", "Topics & progress", () => showTopics(key))
    );
    const metric = (name, count, total) =>
      div(
        "stat",
        h("strong", {}, total ? Math.round((count / total) * 100) + "%" : "—"),
        div("", name, para("small muted", total ? count + " of " + total : "No matching predictions"))
      );
    const calibration = div(
      "paper stack compact settings-card",
      text("eyebrow", "Placement"),
      title(2, "How well did you predict?"),
      metric("Missed when confident", cal.unexpected_misses, cal.confident),
      metric("Passed when doubtful", cal.unexpected_passes, cal.doubtful),
      para(
        "small muted",
        "Only predictions followed by a pass or miss on the same probe count. Partial answers and skipped questions stay out."
      )
    );
    const focus = div(
      "paper topics",
      title(2, "Where to focus"),
      para("muted small", "Repeated misses, assisted answers and topics holding up later work."),
      bottlenecks.length
        ? agendaList(
            bottlenecks,
            (item) =>
              div(
                "topic-entry",
                div(
                  "topic-copy",
                  h("strong", {}, item.title),
                  item.blocking > 0 &&
                    para("small muted", plural(item.blocking, "topic") + " downstream"),
                  item.recent_difficulties >= 2 &&
                    para(
                      "small muted",
                      plural(item.recent_difficulties, "recent attempt") +
                        " without an independent pass · " +
                        item.assisted +
                        " assisted"
                    )
                ),
                item.locked
                  ? text("badge skipped", "Locked")
                  : !data.in_progress &&
                      button(
                        "link",
                        "Practice " + item.title,
                        () => enter(key, "new", { ...state.options, mode: "extra", topic: item.id }),
                        "Practice",
                        icon("arrow", 16)
                      )
              ),
            "Show more topics"
          )
        : para("muted", "No recurring difficulties or blocked topics right now.")
    );
    const requests = div(
      "paper topics agenda-requests",
      title(2, "Material to prepare"),
      para(
        "muted small",
        "Share the brief with a tutor or agent. It includes topic descriptions and prompts. Check it before sharing."
      )
    );
    for (const [reason, label] of [
      ["needs_practice", "Add checked exercises"],
      ["needs_variant", "Write fresh problems"],
      ["rewrite", "Replace unclear probes"],
      ["thin_topic", "Add variety where useful"],
    ]) {
      const matching = brief.requests.filter((x) => x.reason === reason);
      if (!matching.length) continue;
      const shelf = h(
        "details",
        { class: "shelf" },
        h("summary", {}, label + " (" + matching.length + ")", icon("down"))
      );
      shelf.addEventListener("toggle", () => {
        if (!shelf.open || shelf.querySelector(".topic-list")) return;
        shelf.append(
          agendaList(
            matching,
            (r) =>
              div(
                "topic-entry",
                div(
                  "topic-copy",
                  h("strong", {}, r.title),
                  r.title !== r.probe && para("small muted", r.probe)
                )
              ),
            "Show more requests"
          )
        );
      });
      requests.append(shelf);
    }
    if (brief.requests.length)
      requests.append(
        button(
          "primary",
          "Download course brief",
          () =>
            downloadText("course-brief.json", JSON.stringify(brief, null, 2) + "\n", "application/json"),
          icon("download"),
          "Download course brief"
        )
      );
    else requests.append(para("muted", "Your course has no outstanding requests."));
    const a = data.anki;
    const queue =
      a &&
      div(
        "paper stack compact settings-card",
        text("eyebrow", "Anki"),
        title(2, a.deck),
        para(
          "",
          (a.counts.due || 0) +
            " due · " +
            (a.counts.new || 0) +
            " new · " +
            (a.counts.scheduled || 0) +
            " scheduled"
        ),
        para(
          "small muted",
          (a.counts.missing || 0) +
            " missing · " +
            (a.counts.changed || 0) +
            " changed · " +
            (a.counts.inactive || 0) +
            " suspended or buried"
        ),
        para(
          "small",
          a.use_anki
            ? plural(a.delegated, "local review") + " handed off to Anki."
            : "Benkyou still schedules these reviews."
        ),
        para(
          "small muted",
          "Snapshot from " +
            new Date(a.day * 86400000).toLocaleDateString(undefined, { timeZone: "UTC" }) +
            ". Use benkyou anki with --pull to refresh."
        )
      );
    show(
      libraryHeader("library"),
      div(
        "wrap topic-intro",
        button("plain back", "All sets", () => leave(), icon("back", 17), "All sets"),
        text("eyebrow", "Course health"),
        title(1, data.target)
      ),
      div(
        "wrap study-layout topic-layout agenda",
        div("stack", focus, requests),
        div("stack", schedule, calibration, queue)
      )
    );
    document.title = data.target + " · Course health";
  });
}
