"use strict";

// The token is read once and lives only in this closure. It is never written into the
// DOM, a link, or an error message: anything on the page can be copied out of a
// screenshot, and this one grants command execution.
var TOKEN = new URLSearchParams(location.search).get("t") || "";

var SAVE_DEBOUNCE_MS = 400;

var $ = function (id) { return document.getElementById(id); };

var S = {
  items: [],          // session items, in order
  i: 0,               // index the server considers current
  start: 0,           // index at load: earlier items have no state we can honestly show
  ex: null,           // current exercise payload
  files: [],          // [{path, content, dirty}]
  active: 0,
  marks: {},          // index -> passed | failed | broken, from this session's submits
  submitted: false,
  busy: false,
  done: false
};

/* ---------- markdown ---------------------------------------------------------
 * A subset renderer, not a parser. Escaping happens once up front so every branch
 * below is free to emit tags: no branch can be tricked into passing author HTML
 * through, because by the time it runs there is no HTML left in the input.
 */

function esc(s) {
  return String(s).replace(/[&<>"]/g, function (c) {
    return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c];
  });
}

function inline(s) {
  var code = [];
  s = s.replace(/`([^`]+)`/g, function (_, c) { code.push(c); return "\u0000" + (code.length - 1) + "\u0000"; });
  s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
       .replace(/(^|[^*\w])\*([^*\n]+)\*/g, "$1<em>$2</em>")
       .replace(/(^|[^_\w])_([^_\n]+)_/g, "$1<em>$2</em>");
  return s.replace(/\u0000(\d+)\u0000/g, function (_, n) { return "<code>" + code[n] + "</code>"; });
}

function md(src) {
  var lines = esc(src == null ? "" : src).replace(/\r\n?/g, "\n").split("\n");
  var out = [], para = [], list = null, fence = null, buf = [], m;
  var flushP = function () { if (para.length) { out.push("<p>" + inline(para.join(" ")) + "</p>"); para = []; } };
  var flushL = function () { if (list) { out.push("</" + list + ">"); list = null; } };
  var flushF = function () {
    out.push("<pre><code>" + buf.join("\n") + "</code></pre>");
    fence = null; buf = [];
  };
  for (var k = 0; k < lines.length; k++) {
    var ln = lines[k];
    if (fence !== null) { if (/^\s*```/.test(ln)) flushF(); else buf.push(ln); continue; }
    if (/^\s*```/.test(ln)) { flushP(); flushL(); fence = ""; continue; }
    if (!ln.trim()) { flushP(); flushL(); continue; }
    if ((m = /^(#{1,6})\s+(.*)$/.exec(ln))) {
      flushP(); flushL();
      out.push("<h" + m[1].length + ">" + inline(m[2].trim()) + "</h" + m[1].length + ">");
      continue;
    }
    if (/^\s*(-{3,}|\*{3,}|_{3,})\s*$/.test(ln)) { flushP(); flushL(); out.push("<hr>"); continue; }
    if ((m = /^\s*([-*+])\s+(.*)$/.exec(ln))) {
      flushP();
      if (list !== "ul") { flushL(); out.push("<ul>"); list = "ul"; }
      out.push("<li>" + inline(m[2]) + "</li>");
      continue;
    }
    if ((m = /^\s*\d+[.)]\s+(.*)$/.exec(ln))) {
      flushP();
      if (list !== "ol") { flushL(); out.push("<ol>"); list = "ol"; }
      out.push("<li>" + inline(m[1]) + "</li>");
      continue;
    }
    if ((m = /^\s*&gt;\s?(.*)$/.exec(ln))) { flushP(); flushL(); out.push("<blockquote>" + inline(m[1]) + "</blockquote>"); continue; }
    // A bare line under a list item continues that item rather than opening a paragraph
    // inside a <ul>, which would be invalid and would lose the indent.
    if (list) { out[out.length - 1] = out[out.length - 1].replace(/<\/li>$/, " " + inline(ln.trim()) + "</li>"); continue; }
    para.push(ln.trim());
  }
  if (fence !== null) flushF();
  flushP(); flushL();
  return out.join("\n");
}

/* ---------- transport ------------------------------------------------------- */

function showError(msg) {
  $("errmsg").textContent = msg;
  $("err").hidden = false;
}

function clearError() { $("err").hidden = true; }

// Every API failure has to arrive as prose. A rejected fetch means the server is gone,
// which is the common case (the tab outlived the process) and deserves to say so.
async function api(method, path, body) {
  var init = { method: method, headers: { "X-Benkyou-Token": TOKEN }, cache: "no-store" };
  if (body !== undefined) {
    init.headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(body);
  }
  var res;
  try {
    res = await fetch(path, init);
  } catch (e) {
    throw new Error("cannot reach benkyou at " + location.origin + " - is the server still running?");
  }
  var text = await res.text();
  var json = null;
  try { json = JSON.parse(text); } catch (e) { /* fall through to the status line */ }
  if (!res.ok) {
    var detail = json && json.error ? json.error : text.trim().slice(0, 300);
    throw new Error(res.status + " " + path + ": " + (detail || res.statusText));
  }
  if (json === null) throw new Error(path + ": response was not JSON");
  return json;
}

/* ---------- editor ---------------------------------------------------------- */

function mountEditor(files) {
  var host = $("host");
  host.textContent = "";
  files.forEach(function (f, n) {
    var ta = document.createElement("textarea");
    ta.className = "ta";
    ta.value = f.content;
    ta.hidden = n !== 0;
    ta.setAttribute("aria-label", f.path || "Code editor");
    installCodeEditing(ta);
    ta.addEventListener("input", function () { onEdit(n, ta.value); });
    host.appendChild(ta);
  });
  $("filename").textContent = files.length === 1 ? files[0].path : "";
}

/* ---------- saving ---------------------------------------------------------- */

var saveTimer = null, savingFiles = null;

function setSave(cls, text) {
  $("save").className = "save " + cls;
  $("savetxt").textContent = text;
}

function dirtyCount() { return S.files.filter(function (f) { return f.dirty; }).length; }

function onEdit(n, value) {
  var f = S.files[n];
  if (!f || f.content === value) return;
  f.content = value;
  f.dirty = true;
  setSave("dirty", "unsaved");
  clearTimeout(saveTimer);
  saveTimer = setTimeout(function () { flush(); }, SAVE_DEBOUNCE_MS);
}

// Every path that grades or executes calls this first. A Run against a stale file on
// disk is the single most confusing failure this tool could produce.
async function flush() {
  clearTimeout(saveTimer);
  if (savingFiles) return savingFiles;
  if (!dirtyCount()) return true;
  setSave("dirty", "saving");
  savingFiles = (async function () {
    try {
      while (dirtyCount()) {
        var f = S.files.find(function (file) { return file.dirty; });
        var sent = f.content;
        await api("PUT", "/api/file", { i: S.i, path: f.path, content: sent });
        if (f.content === sent) f.dirty = false;
      }
      setSave("saved", "saved");
      return true;
    } catch (e) {
      setSave("error", "save failed");
      showError(e.message);
      return false;
    }
  })();
  try { return await savingFiles; } finally { savingFiles = null; }
}

/* ---------- rendering ------------------------------------------------------- */

function renderStrip() {
  var n = S.items.length;
  $("count").textContent = n ? "item " + (S.i + 1) + " of " + n : "";
  var dots = $("dots");
  dots.textContent = "";
  S.items.forEach(function (it, k) {
    var d = document.createElement("i");
    var mark = S.marks[k] || (k < S.start ? "unknown" : "untried");
    d.className = mark + (k === S.i ? " here" : "");
    d.title = (k + 1) + ". " + (it.title || "untitled") + " - " +
      (mark === "unknown" ? "state unknown, submitted before this session" : mark);
    dots.appendChild(d);
  });
}

function renderTabs() {
  var tabs = $("tabs");
  tabs.textContent = "";
  tabs.hidden = S.files.length < 2;
  S.files.forEach(function (f, n) {
    var b = document.createElement("button");
    b.type = "button";
    b.textContent = f.path;
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", String(n === S.active));
    b.onclick = function () { selectFile(n); };
    tabs.appendChild(b);
  });
}

function selectFile(n) {
  S.active = n;
  renderTabs();
  var boxes = $("host").children;
  for (var i = 0; i < boxes.length; i++) boxes[i].hidden = i !== n;
  if (boxes[n]) boxes[n].focus();
}

function renderControls() {
  var last = S.i >= S.items.length - 1;
  $("run").hidden = !(S.ex && S.ex.run_cmd);
  $("submit").disabled = S.busy || !S.ex;
  $("run").disabled = S.busy || !S.ex;
  $("next").hidden = !(S.submitted && !last);
  $("next").disabled = S.busy;
  $("finish").hidden = !(S.submitted && last);
  $("finish").disabled = S.busy;
}

function emptyOutput() {
  var out = $("out");
  out.textContent = "";
  var p = document.createElement("p");
  p.className = "hint";
  if (S.ex && S.ex.run_cmd) {
    p.append("Run executes ");
    var c = document.createElement("code");
    c.textContent = S.ex.run_cmd;
    p.append(c, " in the exercise directory, killed after " +
      ((S.ex.limits && S.ex.limits.learner_secs) || "?") + "s. Submit grades it.");
  } else {
    p.textContent = "This exercise has no run command. Edit the files and Submit to grade.";
  }
  out.appendChild(p);
}

function block(label, text) {
  var wrap = document.createDocumentFragment();
  var h = document.createElement("div");
  h.className = "lbl";
  h.textContent = label;
  var pre = document.createElement("pre");
  pre.textContent = text && text.length ? text : "(empty)";
  wrap.append(h, pre);
  return wrap;
}

function renderRun(r) {
  var out = $("out");
  out.textContent = "";
  var head = document.createElement("p");
  head.className = "hint";
  head.textContent = r.timed_out
    ? "timed out after " + fmt(r.secs) + "s, process group killed"
    : "exit " + r.exit + " in " + fmt(r.secs) + "s";
  if (r.timed_out) head.style.color = "var(--warn)";
  out.appendChild(head);
  out.appendChild(block("stdout", r.stdout));
  out.appendChild(block("stderr", r.stderr));
}

function fmt(secs) {
  return typeof secs === "number" ? secs.toFixed(2) : String(secs);
}

// CheckBroken says the grader is at fault. Blurring that into Fail is how a learner
// starts distrusting every red result they see, so it gets its own colour and words.
function renderVerdict(v) {
  var out = $("out");
  out.textContent = "";
  var name = String(v.verdict || "unknown");
  var cls = name === "Pass" ? "pass" : name === "CheckBroken" ? "broken" : "fail";
  var card = document.createElement("div");
  card.className = "verdict " + cls;
  var h = document.createElement("h3");
  h.textContent = name;
  card.appendChild(h);

  if (cls === "pass") {
    card.appendChild(para("Every gating dimension scored 1.0."));
  } else if (cls === "broken") {
    card.appendChild(para("The grader for this exercise is broken. That is the exercise author's fault, not yours. Nothing you write to the solution can turn this green - the check itself has to be fixed."));
  } else {
    card.appendChild(para(name === "Timeout"
      ? "The graded run hit its deadline before finishing."
      : "These dimensions did not reach 1.0:"));
    var dims = v.dims && typeof v.dims === "object" ? v.dims : {};
    var failed = Object.keys(dims).filter(function (k) { return !(Number(dims[k]) >= 1); }).sort();
    if (failed.length) {
      var dl = document.createElement("dl");
      failed.forEach(function (k) {
        var dt = document.createElement("dt");
        dt.textContent = k;
        var dd = document.createElement("dd");
        dd.textContent = fmt(Number(dims[k]));
        dl.append(dt, dd);
      });
      card.appendChild(dl);
    } else {
      card.appendChild(para("The grader reported no dimension scores."));
    }
  }

  var pre = document.createElement("pre");
  pre.textContent = v.detail && String(v.detail).length ? String(v.detail) : "(no detail)";
  card.appendChild(pre);

  if (v.recorded === false) {
    card.appendChild(para("Not recorded: this attempt did not reach the state file.", "note"));
  }
  out.appendChild(card);
}

function para(text, cls) {
  var p = document.createElement("p");
  if (cls) p.className = cls;
  p.textContent = text;
  return p;
}

/* ---------- flight ---------------------------------------------------------- */

var tick = null;

function busy(on, label) {
  S.busy = on;
  $("host").inert = on;
  renderControls();
  clearInterval(tick);
  if (!on) { $("timer").textContent = ""; return; }
  var t0 = Date.now();
  var paint = function () {
    $("timer").textContent = "";
    var s = document.createElement("span");
    s.className = "spin";
    $("timer").append(s, " " + label + " " + ((Date.now() - t0) / 1000).toFixed(1) + "s");
  };
  paint();
  tick = setInterval(paint, 100);
}

async function doRun() {
  if (S.busy || S.done || !S.ex || !S.ex.run_cmd) return;
  clearError();
  busy(true, "running");
  try {
    if (!await flush()) { busy(false); return; }
    renderRun(await api("POST", "/api/run", { i: S.i }));
  } catch (e) {
    showError(e.message);
  } finally {
    busy(false);
  }
}

async function doSubmit() {
  if (S.busy || S.done || !S.ex) return;
  clearError();
  busy(true, "grading");
  try {
    if (!await flush()) { busy(false); return; }
    var v = await api("POST", "/api/submit", { i: S.i });
    renderVerdict(v);
    S.marks[S.i] = v.verdict === "Pass" ? "passed" : v.verdict === "CheckBroken" ? "broken" : "failed";
    S.submitted = true;
    renderStrip();
  } catch (e) {
    showError(e.message);
  } finally {
    busy(false);
  }
}

async function doNext() {
  if (S.busy || S.done) return;
  clearError();
  busy(true, "advancing");
  try {
    if (!await flush()) { busy(false); return; }
    var r = await api("POST", "/api/next", { i: S.i });
    // Stay busy through the load: enabling Submit against a half-swapped exercise
    // would grade the previous item's files.
    if (r.done) { S.submitted = true; S.i = S.items.length - 1; renderControls(); return; }
    await loadExercise(r.index);
  } catch (e) {
    showError(e.message);
  } finally {
    busy(false);
  }
}

async function doFinish() {
  if (S.busy) return;
  clearError();
  busy(true, "closing");
  try {
    if (!await flush()) { busy(false); return; }
    await api("POST", "/api/done", { i: S.i });
    S.done = true;
    clearInterval(tick);
    document.body.textContent = "";
    var p = document.createElement("p");
    p.id = "closed";
    p.textContent = "Session closed. You can close this tab.";
    document.body.appendChild(p);
  } catch (e) {
    showError(e.message);
    busy(false);
  }
}

/* ---------- loading -------------------------------------------------------- */

async function loadExercise(i) {
  var ex = await api("GET", "/api/exercise/" + i, undefined);
  S.i = typeof ex.i === "number" ? ex.i : i;
  S.ex = ex;
  S.submitted = false;
  S.files = (ex.files || []).filter(function (f) { return f.content != null; }).map(function (f) {
    return { path: f.path, content: f.content == null ? "" : f.content, dirty: false };
  });
  if (!S.files.length) {
    var fallback = "solution.txt";
    while ((ex.files || []).some(function (f) { return f.path === fallback; })) fallback = "_" + fallback;
    S.files = [{ path: fallback, content: "", dirty: false }];
  }
  S.active = 0;

  var item = S.items[S.i] || {};
  $("title").textContent = item.title || "exercise " + (S.i + 1);
  $("concept").textContent = [item.concept, item.kind].filter(Boolean).join(" / ");
  $("guidance").textContent = ex.guidance ? "guidance: " + ex.guidance : "";
  $("inst").className = "";
  $("inst").innerHTML = md(ex.instruction_md) || '<p class="hint">This exercise ships no instructions.</p>';

  mountEditor(S.files);
  renderTabs();
  renderStrip();
  renderControls();
  setSave("saved", "saved");
  emptyOutput();
}

async function boot() {
  try {
    var sess = await api("GET", "/api/session", undefined);
    S.items = sess.items || [];
    S.start = S.i = typeof sess.index === "number" ? sess.index : 0;
    await loadExercise(S.i);
    clearError();
  } catch (e) {
    showError(e.message);
    $("title").textContent = "no session";
    mountEditor([{ path: "", content: "" }]);
    $("inst").className = "hint";
    $("inst").textContent = "";
    $("inst").appendChild(para("The server did not answer, so there is no exercise to show. The editor below works, but nothing it holds will be saved or graded."));
    var retry = document.createElement("button");
    retry.type = "button";
    retry.textContent = "Retry";
    retry.onclick = function () { location.reload(); };
    $("inst").appendChild(retry);
    renderControls();
  }
}

/* ---------- wiring --------------------------------------------------------- */

$("run").onclick = doRun;
$("submit").onclick = doSubmit;
$("next").onclick = doNext;
$("finish").onclick = doFinish;
$("errx").onclick = clearError;

document.addEventListener("keydown", function (e) {
  if (e.isComposing || e.keyCode === 229 || !(e.ctrlKey || e.metaKey)) return;
  if (e.key === "Enter") {
    e.preventDefault();
    e.shiftKey ? doSubmit() : doRun();
  } else if (e.key === "s" || e.key === "S") {
    // The browser's own save dialog on a page like this is pure noise.
    e.preventDefault();
    flush();
  }
});

// Leaving with unsaved text would silently discard it; the debounce window is short
// but a Cmd-W lands inside it often enough to matter.
window.addEventListener("beforeunload", function (e) {
  if (!S.done && dirtyCount()) { e.preventDefault(); e.returnValue = ""; }
});

for (var g of document.querySelectorAll(".gutter")) {
  g.addEventListener("pointerdown", function (e) {
    var col = e.currentTarget.dataset.col;
    var panes = $("panes");
    var left = panes.getBoundingClientRect().left;
    var base = col === "2" ? panes.children[1].getBoundingClientRect().right - left : 0;
    e.currentTarget.setPointerCapture(e.pointerId);
    var move = function (ev) {
      var w = Math.max(180, ev.clientX - left - base);
      panes.style.setProperty("--c" + col, w + "px");
    };
    var up = function () {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  });
}

boot();
