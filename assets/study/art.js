// All marks are local. Nothing in these drawings comes from study material.
const paths = {
  plus: "M12 5v14M5 12h14",
  arrow: "M4 12h16m-7-7 7 7-7 7",
  back: "M20 12H4m7-7-7 7 7 7",
  down: "m6 9 6 6 6-6",
  star: "m12 3 2.9 5.8 6.5 1-4.7 4.5 1.1 6.4L12 17.6 6.2 20.7l1.1-6.4-4.7-4.5 6.5-1Z",
  check: "m4 12 5 5L20 6",
  close: "M6 6l12 12M6 18 18 6",
  power: "M12 2v10M6 5a9 9 0 1 0 12 0",
  pause: "M8 5v14m8-14v14",
  play: "m7 4 12 8-12 8Z",
  clock: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 7v5l3 2",
  layers: "m3 7 9-4 9 4-9 4ZM3 12l9 4 9-4M3 17l9 4 9-4",
  notes: "M6 3h12q2 0 2 2v14q0 2-2 2H6V3ZM4 7h4m-4 5h4m-4 5h4m4-10h4m-4 4h4",
  book: "M12 6q-4-3-10-2v14q6-1 10 2 4-3 10-2V4q-6-1-10 2v14",
  settings: "M3 7h3m6 0h9M3 17h9m6 0h3M12 7a3 3 0 1 1-6 0 3 3 0 1 1 6 0m6 10a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  hint: "M9 17c0-3-4-4-4-8a7 7 0 1 1 14 0c0 4-4 5-4 8ZM10 21h4",
  skip: "m4 5 11 7-11 7ZM19 5v14",
  repeat: "M3 5v6h6M4 11a8 8 0 1 1 2 7",
  edit: "m4 15 12-12 5 5-12 12-6 1ZM14 5l5 5",
  upload: "M12 16V3M6 9l6-6 6 6M4 16v5h16v-5",
  download: "M12 3v13M6 10l6 6 6-6M4 16v5h16v-5",
  code: "m7 7-5 5 5 5m10-10 5 5-5 5M14 4l-4 16",
  flag: "M5 22V3q4-2 8 0t7 0v11q-3 2-7 0t-8 0",
  copy: "M9 9h12v12H9zM15 6V3H3v12h3",
  help: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M9 9a3 3 0 1 1 4.5 2.6Q12 12 12 14m0 3v.1",
  expand: "M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5",
  shrink: "M9 4v5H4m16 0h-5V4m0 16v-5h5M4 15h5v5",
};
const svgNS = "http://www.w3.org/2000/svg";
function icon(name, size = 18, filled = false) {
  const svg = document.createElementNS(svgNS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("width", size);
  svg.setAttribute("height", size);
  const p = document.createElementNS(svgNS, "path");
  p.setAttribute("d", paths[name]);
  p.setAttribute("fill", filled ? "currentColor" : "none");
  p.setAttribute("stroke", "currentColor");
  p.setAttribute("stroke-width", "1.8");
  p.setAttribute("stroke-linecap", "round");
  p.setAttribute("stroke-linejoin", "round");
  svg.append(p);
  return svg;
}
function wordmark() {
  const mark = h("span", { class: "mark", "aria-hidden": "true" });
  mark.innerHTML =
    '<svg viewBox="0 0 36 36"><rect width="36" height="36" rx="9" fill="currentColor"/><path fill="#fffaf0" d="M5.5 9.5Q12 8.3 17 12.2V28Q12.1 24.2 5.5 25ZM30.5 9.5Q24 8.3 19 12.2V28Q23.9 24.2 30.5 25Z"/><path d="m15 5 1 3m5-3-1 3" stroke="#fffaf0" stroke-width="1.5" stroke-linecap="round"/></svg>';
  return h("span", { class: "wordmark" }, mark, "Benkyou");
}
const drawing = {
  mandarin: `
    <ellipse cx="165" cy="145" rx="111" ry="7" fill="#b86c51" opacity=".32" stroke="none"/>
    <circle cx="137" cy="84" r="67" fill="#ee9476" stroke="none"/>
    <path fill="#f8e8bf" d="M99 91C60 26 180 10 190 86l-9 3C170 31 80 43 108 87Z"/>
    <path d="m103 53 6 8m1-12 6 8m2-11 4 8m4-10 3 8m6-9 1 8m7-8-1 8m7-7-1 8m9-5-3 8" fill="none" stroke-width="1.4"/>
    <path d="M114 94Q97 99 77 78L62 83Q70 91 76 103T110 124" fill="#ffefd4"/>
    <path fill="#e84d32" d="M106 81Q118 73 150 73Q177 74 186 84C209 105 201 132 173 143H119C89 137 84 103 106 81Z"/>
    <path d="M104 85Q140 96 188 86M117 139q23 5 57 0" fill="none"/>
    <path fill="#fff1cc" d="M103 81Q146 46 187 82Q149 92 103 81Z"/>
    <path d="M137 66c-6-12 16-12 14 0z" fill="#244534"/>
    <path fill="#fff1cc" d="M157 110q-20-14-27 1 1 13 19 10-4 14 11 11 9-3 4-12 18-1 16-13-6-13-18-3 5-14-5-14-13 2 0 20Z"/>
    <circle cx="158" cy="113" r="5" fill="#f4bd3e"/>
    <ellipse cx="221" cy="139" rx="42" ry="7" fill="#fff1cc"/>
    <path fill="#fff1cc" d="M192 104Q196 140 210 140h21Q246 133 250 104Z"/>
    <path d="M195 117q29 8 51 0l-3 9q-24 6-45 0Z" fill="#28705b"/>
    <ellipse cx="221" cy="104" rx="29" ry="7" fill="#faecbe"/>
    <ellipse cx="221" cy="106" rx="22" ry="4" fill="#bf732c"/>
    <path d="M215 88c10-12-12-16 0-29m15 30c13-14-18-19 5-43" fill="none" stroke-width="2.8"/>
    <path d="M54 130Q58 111 78 118Q68 133 54 130Zm215-68q-2-15 12-22 3 14-12 22Z" fill="#4f8b58"/>
    <path d="M48 49v16m-8-8h16m211 33v13m-6-6h12" fill="none"/>
  `,
  chemistry: `
    <ellipse cx="161" cy="146" rx="106" ry="7" fill="#558773" stroke="none" opacity=".32"/>
    <circle cx="170" cy="82" r="68" fill="#8cbfa8" stroke="none"/>
    <path d="M64 61 91 44l21 10M207 57l24-19 28 18-1 29-25 15" fill="none"/>
    <g fill="#fcf3d8"><circle cx="64" cy="61" r="10"/><circle cx="91" cy="44" r="8"/><circle cx="259" cy="56" r="10"/><circle cx="258" cy="85" r="7"/></g>
    <circle cx="231" cy="38" r="14" fill="#ec794c"/>
    <path d="M121 37v39L85 133q-6 12 8 12h92q14 0 7-12l-36-57V37Z" fill="#fff9e9"/>
    <rect x="115" y="30" width="47" height="10" rx="5" fill="#f8dda3"/>
    <path d="M116 94q16 11 45 0l25 44H91Z" fill="#efae29"/>
    <path d="m147 55 9 0m-9 10h9m-9 10h9m-4 10h10m-44 15-15 26" fill="none"/>
    <g fill="#fff6dc"><circle cx="128" cy="121" r="7"/><circle cx="146" cy="109" r="4"/><circle cx="133" cy="86" r="4"/></g>
    <g fill="#fcecbd"><circle cx="137" cy="10" r="4"/><circle cx="113" cy="16" r="6"/></g>
    <g transform="rotate(14 205 113)">
      <path d="M190 65h27v65q0 28-27 11Z" fill="#fffaed"/>
      <path d="M194 93q9-4 19 1v39c0 16-19 15-19 0Z" fill="#529e94"/>
      <path d="M204 104h9m-9 10h9m-9 10h9" fill="none"/>
      <rect x="186" y="58" width="35" height="9" rx="4" fill="#fff9e9"/>
    </g>
    <path d="M64 105v16m-8-8h16m189-1v17m-8-9h16m-80-95v14m-7-7h14" fill="none"/>
  `,
  algorithms: `
    <ellipse cx="158" cy="146" rx="114" ry="7" fill="#6565a1" opacity=".32" stroke="none"/>
    <circle cx="160" cy="84" r="67" fill="#a7a8d8" stroke="none"/>
    <g transform="rotate(-6 154 87)">
    <rect x="83" y="35" width="164" height="103" rx="10" fill="#3a497e"/>
    <rect x="77" y="29" width="164" height="103" rx="10" fill="#fff7de"/>
    <path d="M78 52h162" fill="none"/>
    <g fill="#ed6843"><circle cx="91" cy="41" r="4"/><circle cx="105" cy="41" r="4" fill="#efb231"/><circle cx="119" cy="41" r="4" fill="#9dc79f"/></g>
    <path d="M110 68 96 78l14 10m29-20 14 10-14 10m-20 3 11-26" fill="none" stroke-width="4"/>
    <path d="M173 73h46m-46 12h27M97 105h50m-32 13h50" fill="none" stroke-width="4" stroke="#636da6"/>
    </g>
    <path d="M163 122v-15q0-6 7-6h75q7 0 7 7v14" fill="none"/>
    <g fill="#b4c2ec"><rect x="145" y="115" width="36" height="32" rx="5" fill="#fac048"/><rect x="189" y="115" width="36" height="32" rx="5" fill="#fff7de"/><rect x="233" y="115" width="36" height="32" rx="5" fill="#fac048"/></g>
    <g fill="none" stroke-width="3"><path d="m167 123-9 10h12m-4-6v12m37-12c0-9 13-5 8 1l-8 10h10m33-15h10l-9 16"/></g>
    <path d="M39 80h14V68l21 20-21 20V96H39Z" fill="#ef6745"/>
    <path d="M55 37v16m-8-8h16m201 14v16m-8-8h16" fill="none"/>
  `,
  workshop: `
    <ellipse cx="160" cy="145" rx="121" ry="8" fill="#b98d44" opacity=".38" stroke="none"/>
    <circle cx="153" cy="85" r="69" fill="#efc365" stroke="none"/>
    <g transform="rotate(-7 135 90)">
      <path d="M74 88h120v45H74a22 22 0 0 1 0-45Z" fill="#df6244"/>
      <path d="M74 95h117q-8 15 0 31H74a15 15 0 0 1 0-31Z" fill="#fff8da"/>
      <path d="M75 105h91m-75 10h84" stroke="#bd8946"/>
      <path d="M100 114v31l10-8 10 8v-31Z" fill="#70af95"/>
      <path d="M83 49h124v40H83a20 20 0 0 1 0-40Z" fill="#5b908b"/>
      <path d="M83 56h121q-7 13 0 26H83a13 13 0 0 1 0-26Z" fill="#fff8da"/>
      <path d="M84 68h97" stroke="#bd8946"/>
    </g>
    <path d="M175 59v67c0 23 86 23 86 0V59" fill="#7380b6"/>
    <path d="M175 59v42c0 23 86 23 86 0V59" fill="#a6afe0"/>
    <path d="M175 59v20c0 23 86 23 86 0V59" fill="#bac6ee"/>
    <ellipse cx="218" cy="59" rx="43" ry="16" fill="#fff7de"/>
    <g fill="#fff7de"><circle cx="190" cy="82" r="3"/><circle cx="190" cy="105" r="3"/><circle cx="190" cy="129" r="3"/></g>
    <path d="M122 46V24l35 16-35 16Z" fill="#ec6b46"/>
    <path d="M47 38v16m-8-8h16m213 46v18m-9-9h18M245 17v12m-6-6h12"/>
  `,
};
function artwork(name) {
  const frame = h("div", { class: "art " + name, "aria-hidden": "true" });
  frame.innerHTML = `<svg viewBox="0 0 320 168" fill="none" stroke="#222e2a" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">${drawing[name]}</svg>`;
  return frame;
}
