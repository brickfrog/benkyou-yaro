"use strict";

// Both browser modes edit local text files. Use the browser's undo stack
// when possible and keep autosave on the same input path as normal typing.
function installCodeEditing(area) {
  const unit = "    ";
  area.spellcheck = false;
  area.wrap = "off";
  area.autocomplete = "off";
  area.setAttribute("autocorrect", "off");
  area.setAttribute("autocapitalize", "off");
  function insert(text) {
    if (document.execCommand && document.execCommand("insertText", false, text)) return;
    area.setRangeText(text, area.selectionStart, area.selectionEnd, "end");
    area.dispatchEvent(new Event("input", { bubbles: true }));
  }
  area.addEventListener("keydown", (event) => {
    if (
      area.readOnly ||
      event.isComposing ||
      event.keyCode === 229 ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey
    )
      return;
    const start = area.selectionStart,
      end = area.selectionEnd;
    if (event.key === "Tab") {
      if (start === end) {
        // Keep Shift+Tab available to move focus out of the editor.
        if (event.shiftKey) return;
        event.preventDefault();
        insert(unit);
        return;
      }
      event.preventDefault();
      const direction = area.selectionDirection;
      const first = area.value.slice(0, start).lastIndexOf("\n") + 1;
      const selected = area.value.slice(first, end);
      const block = selected.replace(/\n$/, "");
      const changed = event.shiftKey
        ? block.replace(/^(?: {1,4}|\t)/gm, "")
        : block.replace(/^/gm, unit);
      if (block === changed) return;
      area.setSelectionRange(first, first + block.length);
      insert(changed);
      area.setSelectionRange(first, end + changed.length - block.length, direction);
    } else if (event.key === "Enter" && !event.shiftKey) {
      const before = area.value.slice(0, start);
      const line = before.slice(before.lastIndexOf("\n") + 1);
      const indent = line.match(/^[ \t]*/)[0] + (line.trimEnd().endsWith(":") ? unit : "");
      if (!indent) return;
      event.preventDefault();
      insert("\n" + indent);
      const row = before.split("\n").length + 1;
      const y = row * parseFloat(getComputedStyle(area).lineHeight) + 20;
      if (y > area.clientHeight + area.scrollTop) area.scrollTop = y - area.clientHeight;
    }
  });
}
