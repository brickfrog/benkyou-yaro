"use strict";
const $ = (id) => document.getElementById(id);
const app = $("app");
const token = new URL(location.href).searchParams.get("t");
const state = {
  library: null,
  key: null,
  session: null,
  options: null,
  page: "library",
  busy: false,
  edits: {},
  saving: null,
  timer: null,
  started: 0,
  elapsed: 0,
  focus: false,
  composing: false,
};

function h(tag, attributes = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (value === false || value == null) continue;
    if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
    else if (name === "value") node.value = value;
    else node.setAttribute(name, value === true ? "" : String(value));
  }
  node.append(...children.flat().filter((x) => x !== undefined && x !== false && x !== null));
  return node;
}
const div = (cls, ...kids) => h("div", { class: cls }, ...kids);
const text = (cls, ...kids) => h("span", { class: cls }, ...kids);
const para = (cls, ...kids) => h("p", { class: cls }, ...kids);
const title = (level, ...kids) => h("h" + level, {}, ...kids);
const plural = (n, word, many = word + "s") => n + " " + (n === 1 ? word : many);
function button(cls, label, fn, ...children) {
  return h(
    "button",
    {
      type: "button",
      class: cls,
      "aria-label": label,
      onclick: (e) => {
        Promise.resolve()
          .then(() => fn(e))
          .catch(notify);
      },
    },
    ...(children.length ? children : [label])
  );
}
function tool(name, label, fn) {
  const b = button("icon-btn", label, fn, icon(name, 19));
  b.title = label;
  return b;
}
function downloadText(name, body, type = "text/plain") {
  const url = URL.createObjectURL(new Blob([body], { type: type + ";charset=utf-8" }));
  h("a", { download: name, href: url }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}
function notify(error) {
  const box = $("notice");
  box.replaceChildren(text("", error.message || String(error)), tool("close", "Dismiss", clearNotice));
  box.hidden = false;
}
function clearNotice() {
  $("notice").hidden = true;
}
function show(...elements) {
  clearNotice();
  document.querySelector("dialog[open]")?.close();
  app.replaceChildren(...elements);
  window.scrollTo(0, 0);
}
function dialog(heading, content, onClose) {
  const d = h(
    "dialog",
    { "aria-labelledby": "dialog-title" },
    div(
      "dialog-title",
      h("h2", { id: "dialog-title" }, heading),
      tool("close", "Close", () => d.close())
    ),
    content,
    h("p", { class: "form-error", role: "alert", hidden: true })
  );
  d.addEventListener(
    "close",
    () => {
      d.remove();
      onClose?.();
    },
    { once: true }
  );
  document.body.append(d);
  d.showModal();
  return d;
}
function dialogError(d, error) {
  const p = d.querySelector(".form-error");
  p.textContent = error.message;
  p.hidden = false;
  p.scrollIntoView({ block: "nearest" });
}
function clock(t) {
  return Math.floor(t / 60) + ":" + String(t % 60).padStart(2, "0");
}
function estimate(seconds) {
  return seconds < 60 ? seconds + " sec" : Math.ceil(seconds / 60) + " min";
}
function when(day, today) {
  if (day == null) return "";
  const delta = day - today;
  return delta <= 0 ? "today" : delta === 1 ? "tomorrow" : "in " + delta + " days";
}
async function api(path, data) {
  const response = await fetch("/api/" + path, {
    method: data === undefined ? "GET" : "POST",
    headers: { "X-Benkyou-Token": token, "Content-Type": "application/json" },
    body: data === undefined ? undefined : JSON.stringify(data),
    credentials: "omit",
    cache: "no-store",
    referrerPolicy: "no-referrer",
  });
  const result = await response.json();
  if (!response.ok) throw new Error(result.error || "Could not complete this request.");
  return result;
}
function endpoint() {
  return "study?goal=" + encodeURIComponent(state.key);
}
function elapsed() {
  return Math.floor(state.elapsed + (state.started ? (performance.now() - state.started) / 1000 : 0));
}
function stopTime() {
  stopDrill();
  if (state.started) state.elapsed += (performance.now() - state.started) / 1000;
  state.started = 0;
}
function startTime() {
  if (
    !state.started &&
    !document.hidden &&
    state.page === "session" &&
    !document.querySelector("dialog[open]")
  )
    state.started = performance.now();
}
function saveLabel(label) {
  if ($("save-status")) {
    $("save-status").textContent = label;
    $("save-status").classList.toggle("failed", label === "Save failed");
  }
}
function edit(key, value) {
  if (key === "files") state.edits.files = { ...state.edits.files, ...value };
  else state.edits[key] = value;
  saveLabel("Unsaved");
  clearTimeout(state.timer);
  state.timer = setTimeout(() => flush().catch(notify), 320);
}
function dirty() {
  return Object.keys(state.edits).length > 0;
}
function savePayload(extra) {
  return { revision: state.session.revision, edits: { elapsed: elapsed() }, ...extra };
}
// Save one snapshot at a time. An acknowledgement can only clear that
// snapshot. Anything typed while waiting is sent with the new revision.
async function flush() {
  clearTimeout(state.timer);
  if (state.saving) return state.saving;
  if (!dirty()) return;
  state.saving = (async () => {
    while (dirty()) {
      const sent = state.edits;
      state.edits = {};
      saveLabel("Saving…");
      try {
        const result = await api(
          endpoint(),
          savePayload({ action: "save", edits: { ...sent, elapsed: elapsed() } })
        );
        state.session = result;
      } catch (error) {
        state.edits = { ...sent, ...state.edits, files: { ...sent.files, ...state.edits.files } };
        saveLabel("Save failed");
        throw error;
      }
    }
    saveLabel("Saved");
  })();
  try {
    await state.saving;
  } finally {
    state.saving = null;
  }
}
async function exclusive(message, task) {
  if (state.busy) return;
  state.busy = true;
  clearNotice();
  const old = document.activeElement;
  const loading = h("div", { class: "loading", role: "status" }, text("spinner"), message);
  const timer = setTimeout(() => document.body.append(loading), 220);
  app.setAttribute("aria-busy", "true");
  app.inert = true;
  try {
    await task();
  } finally {
    clearTimeout(timer);
    loading.remove();
    app.inert = false;
    app.removeAttribute("aria-busy");
    state.busy = false;
    if (old && old.isConnected) old.focus({ preventScroll: true });
    else if (state.page === "session" && matchMedia("(min-width: 760px)").matches)
      $("answer")?.focus({ preventScroll: true });
  }
}
function setLocation(key) {
  const url = new URL(location.href);
  url.hash = key ? encodeURIComponent(key) : "library";
  history.replaceState(null, "", url);
}
function receive(session) {
  stopTime();
  state.elapsed = Math.max(state.elapsed, session.elapsed || 0);
  state.session = session;
  setLocation(state.key);
  renderStudy();
  startTime();
}
async function enter(key, action = "open", opts = state.options) {
  return exclusive("Preparing your session…", async () => {
    await flush();
    const session = await api("study?goal=" + encodeURIComponent(key), { action, options: opts });
    state.key = key;
    stopTime();
    state.elapsed = 0;
    receive(session);
  });
}
async function act(action, data = {}) {
  const msg = {
    run: "Running examples…",
    submit: "Checking your program…",
    continue: "Preparing your next activity…",
  };
  return exclusive(msg[action] || "Saving progress…", async () => {
    await flush();
    const result = await api(endpoint(), savePayload({ action, ...data }));
    receive(result);
  });
}
async function leave(page = "library") {
  return exclusive("Saving progress…", async () => {
    if (state.page === "session") {
      state.edits.elapsed = elapsed();
      await flush();
    }
    const library = await api("library");
    stopTime();
    state.session = null;
    state.key = null;
    state.library = library;
    setLocation(null);
    if (page === "notebook") await renderNotebook();
    else renderLibrary();
  });
}
function pause() {
  if (state.busy || state.page !== "session" || document.querySelector("dialog[open]")) return;
  stopTime();
  const d = dialog(
    "Take a break",
    div(
      "stack",
      para("muted", "Your timer is paused. Come back to this step when you’re ready."),
      div(
        "footer",
        button("secondary", "Back to sets", async () => {
          d.close();
          await leave();
        }),
        button("primary", "Resume", () => d.close(), icon("play", 16), "Resume")
      )
    ),
    startTime
  );
  state.edits.elapsed = elapsed();
  flush().catch((error) => dialogError(d, error));
}
function finish() {
  stopDrill();
  const d = dialog(
    "Finish this session?",
    div(
      "stack",
      para(
        "muted",
        "Your completed work and notes will be saved. An unsubmitted draft will be left out. To keep your place instead, pause the session."
      ),
      div(
        "footer",
        button("secondary", "Keep studying", () => d.close()),
        button("primary", "Finish session", () => {
          d.close();
          return act("finish");
        })
      )
    )
  );
}
function quit() {
  const d = dialog(
    "Close the study room?",
    div(
      "stack",
      para("muted", "This stops the local server. Your sets and progress stay on this device."),
      div(
        "footer",
        button("secondary", "Cancel", () => d.close()),
        button("primary", "Close study room", async () => {
          try {
            await api("done", {});
            show(
              div(
                "closed",
                wordmark(),
                title(1, "See you next time."),
                para("muted", "The study room has closed. You can close this tab.")
              )
            );
          } catch (e) {
            dialogError(d, e);
          }
        })
      )
    )
  );
}
async function boot() {
  try {
    state.library = await api("library");
    const plan = state.library.options;
    state.options = { ...plan };
    delete state.options.topic;
    const hash = decodeURIComponent(location.hash.slice(1));
    if (hash.startsWith("place/") || hash.startsWith("check/")) {
      await openPlacement(hash.slice(6), hash.startsWith("check/"));
      return;
    }
    const direct = hash || state.library.selected;
    const selected = state.library.goals.find((g) => g.key === direct && !g.error);
    if (direct && selected) {
      if (!hash && plan.topic) {
        await enter(direct, selected.in_progress ? "open" : "new", plan);
      } else await enter(direct);
    } else renderLibrary();
  } catch (error) {
    show(
      div(
        "closed",
        wordmark(),
        title(1, "Couldn’t open this session."),
        para("muted", error.message),
        button("primary", "Try again", boot),
        state.library && button("link", "All sets", () => leave())
      )
    );
  }
}
window.addEventListener("beforeunload", (e) => {
  if (dirty() || state.saving) {
    e.preventDefault();
    e.returnValue = "";
  }
});
window.addEventListener("compositionstart", () => {
  state.composing = true;
});
window.addEventListener("compositionend", () => {
  state.composing = false;
});
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    stopTime();
    if (state.page === "session" && !state.busy) {
      state.edits.elapsed = elapsed();
      flush().catch(notify);
    }
  } else startTime();
});
setInterval(() => {
  if ($("clock")) $("clock").textContent = clock(elapsed());
}, 1000);
setInterval(() => {
  if (state.started && !state.busy && !state.saving && !dirty() && !state.composing) {
    state.edits.elapsed = elapsed();
    flush().catch(notify);
  }
}, 30000);
