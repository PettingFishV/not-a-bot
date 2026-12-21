#!/usr/bin/env node
// Compare two hemingway.mjs results (e.g. --path direct vs --path browser).
// Usage: hemingway-compare.mjs A.json B.json
// Exit 0 when stats, per-subtype counts and flagged spans all match, else 1.
// Weakener spans are compared once per span: the browser shows one highlight
// for a span with two subtypes, so its subtype must be one of the other side's.
import fs from "node:fs";

const [a, b] = process.argv.slice(2).map((f) => JSON.parse(fs.readFileSync(f, "utf8")));
if (!a || !b) { process.stderr.write("usage: hemingway-compare.mjs A.json B.json\n"); process.exit(2); }
const diffs = [];
for (const k of ["grade", "words", "sentences", "paragraphs", "letters", "characters", "readingTimeSecs",
  "veryHardSentences", "hardSentences", "weakeners", "simplerAlternatives"]) {
  if (a[k] !== b[k]) diffs.push(`${k}: ${a[k]} vs ${b[k]}`);
}
for (const k of new Set([...Object.keys(a.counts || {}), ...Object.keys(b.counts || {})])) {
  if ((a.counts?.[k] ?? 0) !== (b.counts?.[k] ?? 0)) diffs.push(`counts.${k}: ${a.counts?.[k]} vs ${b.counts?.[k]}`);
}
const spans = (r) => {
  const m = new Map();
  for (const f of r.flags || []) {
    if (f.kind.startsWith("writing-issue")) continue; // AI output: compared below, never gates
    const key = `${f.kind}|${f.start}|${f.end}|${f.text}`;
    if (!m.has(key)) m.set(key, new Set());
    if (f.subtype) m.get(key).add(f.subtype);
  }
  return m;
};
const sa = spans(a), sb = spans(b);
for (const [k, subs] of sa) {
  if (!sb.has(k)) { diffs.push(`only in A: ${k}`); continue; }
  const other = sb.get(k);
  if (subs.size && other.size && ![...subs].some((s) => other.has(s))) diffs.push(`subtype: ${k} ${[...subs]} vs ${[...other]}`);
}
for (const k of sb.keys()) if (!sa.has(k)) diffs.push(`only in B: ${k}`);
// Writing issues (API or page-native): count and character-range overlap.
const wi = (r) => (r.flags || []).filter((f) => f.kind.startsWith("writing-issue") && f.start !== null);
const wa = wi(a), wb = wi(b);
const hit = (x, ys) => ys.some((y) => x.start < y.end && y.start < x.end);
const writing = (wa.length || wb.length) ? {
  countA: wa.length, countB: wb.length,
  aOverlappingB: wa.filter((x) => hit(x, wb)).length, bOverlappingA: wb.filter((y) => hit(y, wa)).length,
  sameText: wa.filter((x) => wb.some((y) => y.text.trim() === x.text.trim())).length,
} : undefined;
process.stdout.write(JSON.stringify({ match: diffs.length === 0, spansA: sa.size, spansB: sb.size, diffs, writing }) + "\n");
process.exit(diffs.length ? 1 : 0);
