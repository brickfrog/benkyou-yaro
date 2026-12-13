// Course strings remain text nodes. The few recognized delimiters only
// create fixed, local presentation elements, including inside headings.
function formula(source) {
  const row = text("formula");
  let start = 0;
  const marks = /([_^])(?:\{([^{}\n]+)\}|([^\s{}]))|\\(times|cdot|le|ge|pm|to)\b/g;
  for (const m of source.matchAll(marks)) {
    row.append(source.slice(start, m.index));
    if (m[4]) row.append({ times: "×", cdot: "·", le: "≤", ge: "≥", pm: "±", to: "→" }[m[4]]);
    else row.append(h(m[1] === "^" ? "sup" : "sub", {}, m[2] || m[3]));
    start = m.index + m[0].length;
  }
  row.append(source.slice(start));
  return row;
}

function inlineText(source) {
  const out = [];
  let start = 0;
  const marks = /`([^`\n]+)`|\\\((.+?)\\\)|\$([^\s$\n](?:[^$\n]*[^\s$\n])?)\$/g;
  for (const m of source.matchAll(marks)) {
    out.push(source.slice(start, m.index));
    out.push(m[1] ? h("code", { class: "inline-code" }, m[1]) : formula(m[2] || m[3]));
    start = m.index + m[0].length;
  }
  out.push(source.slice(start));
  return out;
}

function richText(source, lesson = false) {
  const parts = [];
  function prose(value) {
    if (!lesson) parts.push(...inlineText(value));
    else {
      for (const block of value.split(/\n[ \t]*\n+/))
        if (block.trim())
          parts.push(para("pre" + (block.includes("\n") ? " passage" : ""), ...inlineText(block)));
    }
  }
  const body = source.replace(/\r\n/g, "\n");
  const blocks = /^```[^\n]*\n([\s\S]*?)^```[ \t]*(?:\n|$)/gm;
  let start = 0;
  for (const match of body.matchAll(blocks)) {
    prose(body.slice(start, match.index).replace(/\n+$/, ""));
    parts.push(h("code", { class: "code-block", dir: "ltr" }, match[1].replace(/\n$/, "")));
    start = match.index + match[0].length;
  }
  prose(body.slice(start));
  return parts;
}
