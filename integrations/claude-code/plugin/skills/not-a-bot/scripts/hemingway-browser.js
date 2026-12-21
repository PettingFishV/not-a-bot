// Page-side scrape of hemingwayapp.com's editor: pastes the text and reads
// the highlights and sidebar. hemingway.mjs runs it as `(<this file>)(arg)`
// in an Orca browser tab. arg: the text, or { text, nativeWriting: true } to
// also wait for the page's own green writing issues (spans only; the DOM has
// no messages). Returns a JSON string in the hemingway.mjs result shape.
async (arg) => {
  const { text, nativeWriting = false } = typeof arg === "string" ? { text: arg } : arg;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const pm = document.querySelector("div.ProseMirror");
  if (!pm || !pm.editor) return JSON.stringify({ error: "editor not found" });
  const press = (label, on) => {
    const b = document.querySelector(`button[aria-label="${label} highlights"]`);
    if (b && (b.getAttribute("aria-pressed") === "true") !== on) b.click();
    return !!b;
  };
  // The page only runs its writing check while that highlight is on.
  press("Writing issue", nativeWriting);
  pm.editor.commands.clearContent(true);
  const dt = new DataTransfer();
  dt.setData("text/plain", text);
  pm.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true }));
  const native = [];
  if (nativeWriting) {
    // Results stream in per paragraph; stop after 30 s with no change.
    let lastN = "", quiet = 0;
    for (let i = 0; i < 300 && quiet < 30; i++) {
      await sleep(1000);
      const now = [...pm.querySelectorAll('span[data-highlight-id][class*="bg-lime-200"]')].map((s) => s.dataset.highlightId).join("|");
      quiet = now === lastN ? quiet + 1 : 0;
      lastN = now;
    }
    const m = new Map();
    for (const s of pm.querySelectorAll('span[data-highlight-id][class*="bg-lime-200"]')) {
      if (!m.has(s.dataset.highlightId)) m.set(s.dataset.highlightId, []);
      m.get(s.dataset.highlightId).push(s);
    }
    for (const list of m.values()) {
      const r = document.createRange();
      r.setStartBefore(list[0]);
      r.setEndAfter(list[list.length - 1]);
      native.push(r.toString());
    }
  }
  // Green writing issues cover weakeners; hide them for the rest of the scrape.
  press("Writing issue", false);
  for (const l of ["Very hard-to-read sentence", "Hard-to-read sentence", "Weakener", "Word with simpler synonym",
    "Adverb", "Passive voice", "Qualifier", "Intensifier", "Weak verb use", "Filler", "Hidden action",
    "Negative or indirect phrase"]) press(l, true);
  // Wait until the highlight set stops changing.
  let last = "", stable = 0;
  for (let i = 0; i < 40 && stable < 3; i++) {
    await sleep(400);
    const now = [...pm.querySelectorAll("span[data-highlight-id]")].map((s) => s.dataset.highlightId + s.className).join("|");
    stable = now === last ? stable + 1 : 0;
    last = now;
  }
  const spans = (cls) => [...pm.querySelectorAll(`span[data-highlight-id][class*="${cls}"]`)];
  const group = (cls) => {
    const m = new Map();
    for (const s of spans(cls)) {
      const id = s.dataset.highlightId;
      if (!m.has(id)) m.set(id, []);
      m.get(id).push(s);
    }
    return m;
  };
  const isWordHl = (n) => n && n.nodeType === 1 && n.dataset.highlightId && !/bg-(red|yellow)-200/.test(n.className);
  const rangeText = (list, sentence = false) => {
    let first = list[0], last = list[list.length - 1];
    // A weakener or simpler word at the start or end of a sentence sits
    // outside the sentence's own spans; widen over it.
    if (sentence) {
      while (isWordHl(first.previousSibling)) first = first.previousSibling;
      while (isWordHl(last.nextSibling)) last = last.nextSibling;
    }
    const r = document.createRange();
    r.setStartBefore(first);
    r.setEndAfter(last);
    const t = r.toString();
    // Sentence spans stop before the closing punctuation; take it too.
    const n = last.nextSibling;
    const m = n && n.nodeType === 3 ? n.textContent.match(/^[.!?]+/) : null;
    return m && sentence ? t + m[0] : t;
  };
  let cursor = 0;
  const locate = (t) => {
    let i = text.indexOf(t, cursor);
    if (i < 0) i = text.indexOf(t);
    if (i >= 0) cursor = i + 1;
    return i;
  };
  const flags = [];
  const add = (kind, subtype, t, extra = {}) => {
    const start = locate(t.trim());
    flags.push({ kind, subtype, text: t.trim(), start: start < 0 ? null : start,
      end: start < 0 ? null : start + t.trim().length, ...extra });
  };
  for (const [cls, kind] of [["bg-red-200", "very-hard"], ["bg-yellow-200", "hard"]]) {
    cursor = 0;
    for (const list of group(cls).values()) add(kind, null, rangeText(list, true));
  }
  // Expand the sidebar: the per-subtype toggles only exist under "View details".
  for (const t of ["Show more stats", "View details"]) {
    const b = [...document.querySelectorAll("button")].find((x) => x.textContent.trim() === t);
    if (b) { b.click(); await sleep(400); }
  }
  // Weakener subtype: toggle each category off and see which ids vanish.
  // Read texts first: toggling re-renders the spans.
  const sky = new Map([...group("bg-sky-200")].map(([id, list]) => [id, rangeText(list)]));
  const violet = [...group("bg-violet-200").values()].map((l) => rangeText(l));
  const subOf = {};
  const subs = [["Adverb", "adverb"], ["Passive voice", "passive"], ["Qualifier", "qualifier"],
    ["Intensifier", "intensifier"], ["Weak verb use", "weak-verb"], ["Filler", "filler"],
    ["Hidden action", "hidden-action"], ["Negative or indirect phrase", "negative"]];
  for (const [label, key] of subs) {
    if (!press(label, false)) continue;
    await sleep(600);
    const left = new Set(spans("bg-sky-200").map((s) => s.dataset.highlightId));
    for (const id of sky.keys()) if (!left.has(id) && !subOf[id]) subOf[id] = key;
    press(label, true);
    await sleep(600);
  }
  cursor = 0;
  for (const [id, t] of sky) add("weakener", subOf[id] || null, t);
  cursor = 0;
  for (const t of violet) add("simpler", null, t);
  cursor = 0;
  for (const t of native) add("writing-issue-native", null, t);
  // Sidebar stats.
  const h = [...document.querySelectorAll("h2")].find((x) => /Grade/.test(x.textContent));
  let box = h;
  for (let i = 0; i < 6 && box; i++) box = box.parentElement;
  const side = box ? box.innerText : "";
  const num = (re) => { const m = side.match(re); return m ? Number(m[1].replace(/,/g, "")) : null; };
  const rt = side.match(/Reading time:\s*(\d+)h (\d+)m (\d+)s/);
  const counts = {};
  for (const [, key] of subs) counts[key] = 0;
  for (const f of flags) if (f.kind === "weakener" && f.subtype) counts[f.subtype]++;
  // A span shows once in the DOM even with two subtypes; the sidebar counts each.
  const sideCounts = {
    adverb: num(/([\d,]+)\s+adverbs?\./), passive: num(/([\d,]+)\s+uses? of passive voice/),
    qualifier: num(/([\d,]+)\s+qualifiers?/), intensifier: num(/([\d,]+)\s+intensifiers?/),
    "weak-verb": num(/([\d,]+)\s+weak verb uses?/), filler: num(/([\d,]+)\s+fillers?/),
    "hidden-action": num(/([\d,]+)\s+hidden actions?/), negative: num(/([\d,]+)\s+negative or indirect/),
  };
  return JSON.stringify({
    source: "hemingwayapp.com",
    grade: num(/Grade (\d+)/),
    words: num(/Words:\s*([\d,]+)/),
    sentences: num(/Sentences:\s*([\d,]+)/),
    paragraphs: num(/Paragraphs:\s*([\d,]+)/),
    letters: num(/Letters:\s*([\d,]+)/),
    characters: num(/Characters:\s*([\d,]+)/),
    readingTimeSecs: rt ? +rt[1] * 3600 + +rt[2] * 60 + +rt[3] : null,
    veryHardSentences: num(/([\d,]+)\s+of [\d,]+ sentences? (?:is|are) very hard/),
    hardSentences: num(/([\d,]+)\s+of [\d,]+ sentences? (?:is|are) hard/),
    weakeners: num(/([\d,]+)\s+weakeners?\./),
    simplerAlternatives: num(/([\d,]+)\s+words? with (?:a )?simpler alternatives?/),
    writingIssues: num(/([\d,]+)\s+writing issues?\./),
    counts: Object.fromEntries(Object.entries(counts).map(([k, v]) => [k, sideCounts[k] ?? v])),
    flags,
  });
}
