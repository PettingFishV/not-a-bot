#!/usr/bin/env node
// Hemingway Editor reading from hemingwayapp.com's own code and API.
//
// Client-side results (grade, stats, hard/very hard sentences, weakeners,
// simpler words): the direct path downloads the site's current JS bundle
// (cached by content-hashed chunk name), loads it in a node:vm context with a
// minimal turbopack module shim, and calls Hemingway's own parser and stats.
// Writing issues (green): POST /api/editor/writing-feedback, an AI check that
// needs a single-use Cloudflare Turnstile token per request, so it runs from
// an Orca browser tab where the page solves Turnstile (hemingway-writing.js).
//
// --path hybrid (default): direct client results + browser writing issues;
//                          falls back to a browser scrape when direct fails.
// --path direct:           offline after the first run; no writing issues.
// --path browser:          browser scrape (hemingway-browser.js) + writing issues;
//                          with --native-writing, the page's own green spans instead
//                          (calibration only: spans without messages, minutes on long text).
//
// Usage: hemingway.mjs [FILE|-] [--format json|text] [--path hybrid|direct|browser]
//                      [--max-grade N] [--strict] [--refresh] [--keep-tab] [--close-tab] [--native-writing] [--raw]
// Exit: 0 ok; 1 --strict failed (grade > max or any very hard sentence);
//       2 usage error; 3 no client-side result; 4 client results but the
//       writing-issue check failed (see writingIssuesError).

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import vm from "node:vm";
import { webcrypto } from "node:crypto";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const SITE = "https://hemingwayapp.com";
// Bundle download origin; override only to test a broken or offline bundle source.
const BUNDLE_SITE = process.env.NAB_HEMINGWAY_BUNDLE_SITE || SITE;
const UA = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
// Module ids in Hemingway's bundle: paragraph parser and document stats.
const PARSER = 415279;
const STATS = 184806;
const CACHE_TTL_MS = 12 * 3600 * 1000;
const CACHE = path.join(process.env.XDG_CACHE_HOME || path.join(os.homedir(), ".cache"), "not-a-bot", "hemingway");
const HERE = path.dirname(fileURLToPath(import.meta.url));

const SUBTYPES = {
  adverb: "adverb", passive: "passive", qualifier: "qualifier", intensifier: "intensifier",
  weakVerbUse: "weak-verb", filler: "filler", hiddenAction: "hidden-action", negativeOrIndirect: "negative",
};
const HINTS = {
  "very-hard": "split into two or more sentences; cut clauses",
  hard: "shorten or split; fewer words per sentence",
  adverb: "cut it or use a stronger verb",
  passive: "name who does it: active voice",
  qualifier: "cut the hedge; say it plainly",
  intensifier: "cut it; let the fact carry the weight",
  "weak-verb": "use a specific verb",
  filler: "cut it",
  "hidden-action": "turn the noun back into a verb",
  negative: "say it positively and directly",
  simpler: "use the simpler word",
};

function parseArgs(argv) {
  const o = { file: "-", format: "json", path: "hybrid", maxGrade: null, strict: false, refresh: false, keepTab: false, closeTab: false, nativeWriting: false, raw: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    const val = () => { if (i + 1 >= argv.length) usage(`${a} needs a value`); return argv[++i]; };
    if (a === "--format") o.format = val();
    else if (a === "--path") o.path = val();
    else if (a === "--max-grade") o.maxGrade = Number(val());
    else if (a === "--strict") o.strict = true;
    else if (a === "--refresh") o.refresh = true;
    else if (a === "--keep-tab") o.keepTab = true;
    else if (a === "--close-tab") o.closeTab = true;
    else if (a === "--native-writing") o.nativeWriting = true;
    else if (a === "--raw") o.raw = true;
    else if (a === "-h" || a === "--help") usage();
    else if (a.startsWith("--")) usage(`unknown flag ${a}`);
    else o.file = a;
  }
  if (!["json", "text"].includes(o.format)) usage("--format is json or text");
  if (!["hybrid", "direct", "browser"].includes(o.path)) usage("--path is hybrid, direct or browser");
  if (o.maxGrade !== null && !Number.isFinite(o.maxGrade)) usage("--max-grade takes a number");
  return o;
}

function usage(msg) {
  if (msg) process.stderr.write(`hemingway: ${msg}\n`);
  process.stderr.write("usage: hemingway.mjs [FILE|-] [--format json|text] [--path hybrid|direct|browser] [--max-grade N] [--strict] [--refresh] [--keep-tab] [--close-tab] [--native-writing] [--raw]\n");
  process.exit(2);
}

async function get(url) {
  const r = await fetch(url, { headers: { "User-Agent": UA }, signal: AbortSignal.timeout(20000) });
  if (!r.ok) throw new Error(`GET ${url}: HTTP ${r.status}`);
  return r.text();
}

// A sandbox global for the bundle: no require, process or fs.
function sandbox() {
  const factories = new Map();
  const ctx = vm.createContext({
    crypto: webcrypto, TextEncoder, TextDecoder, URL, console: { log() {}, warn() {}, error() {} },
    setTimeout, clearTimeout, Error,
    TURBOPACK: { push(arr) {
      let ids = [];
      for (const x of arr.slice(1)) {
        if (typeof x === "number") ids.push(x);
        else if (typeof x === "function") { for (const id of ids) factories.set(id, x); ids = []; }
      }
    } },
  });
  return { ctx, factories };
}

// Minimal turbopack runtime: e.i (ESM import), e.r (require), e.s (exports).
function makeLoader(factories, used) {
  const cache = new Map();
  const slot = (id) => { if (!cache.has(id)) cache.set(id, { exports: {}, ns: null }); return cache.get(id); };
  const load = (id) => {
    if (cache.has(id) && cache.get(id).loaded) return cache.get(id);
    const mod = slot(id);
    mod.loaded = true;
    const f = factories.get(id);
    if (!f) return mod; // side-effect-only import we never need
    used?.add(id);
    const e = {
      i: (d) => { const m = load(d); return m.ns ?? { default: m.exports, ...m.exports }; },
      r: (d) => { const m = load(d); return m.ns ?? m.exports; },
      s: (arr, target) => {
        const m = target === undefined ? mod : slot(target);
        const ns = m.ns ?? (m.ns = {});
        for (let k = 0; k < arr.length;) {
          if (typeof arr[k + 1] === "function") { Object.defineProperty(ns, arr[k], { get: arr[k + 1], enumerable: true, configurable: true }); k += 2; }
          else { ns[arr[k]] = arr[k + 2]; k += 3; }
        }
      },
      v: (x) => { mod.exports = x; },
      m: mod, e: mod.exports,
    };
    f.call(mod.exports, e, mod, mod.exports);
    return mod;
  };
  return load;
}

function evalChunks(chunks) {
  const { ctx, factories } = sandbox();
  const owner = new Map();
  for (const [name, src] of chunks) {
    const before = new Set(factories.keys());
    try { vm.runInContext(src, ctx, { filename: name }); } catch { /* runtime chunk needing a DOM */ }
    for (const id of factories.keys()) if (!before.has(id)) owner.set(id, name);
  }
  return { factories, owner };
}

// Finds Hemingway's paragraph parser and stats modules: by their last known
// ids first, else by source signature, so a re-numbered bundle still loads.
function findModules(factories) {
  const src = (id) => { try { return Function.prototype.toString.call(factories.get(id)); } catch { return ""; } };
  const isParser = (id) => { const s = src(id); return s.includes('type:"paragraph"') && s.includes('"hiddenAction"'); };
  const isStats = (id) => { const s = src(id); return s.includes("4.71") && s.includes("21.43") && s.includes("readingTimeInSecs"); };
  const ids = [...factories.keys()];
  const parser = factories.has(PARSER) && isParser(PARSER) ? PARSER : ids.find(isParser);
  const stats = factories.has(STATS) && isStats(STATS) ? STATS : ids.find(isStats);
  if (parser === undefined || stats === undefined) throw new Error("Hemingway parser or stats module not found in bundle");
  return { parser, stats };
}

// Picks the exported functions by probing: paragraph parser, then document stats.
function bindExports(parserNs, statsNs) {
  const fns = (ns) => Object.keys(ns || {}).filter((k) => { try { return typeof ns[k] === "function"; } catch { return false; } });
  const tryCall = (f, ...a) => { try { return f(...a); } catch { return undefined; } };
  const order = (ns, guess) => [guess, ...fns(ns).filter((k) => k !== guess)].filter((k) => fns(ns).includes(k));
  const B = order(parserNs, "B").map((k) => parserNs[k])
    .find((f) => tryCall(f, { blockId: "probe", textContent: "One probe sentence here." })?.type === "paragraph");
  if (!B) throw new Error("Hemingway paragraph parser export not found");
  const probe = B({ blockId: "probe", textContent: "One probe sentence here." });
  const Y = order(statsNs, "Y").map((k) => statsNs[k])
    .find((f) => { const r = tryCall(f, [probe], { readingLevelTarget: "NORMAL" }); return r && typeof r.readingLevel === "number" && r.highlights && "paragraphs" in r; });
  if (!Y) throw new Error("Hemingway document stats export not found");
  return { parse: B, docStats: Y };
}

function readCache(man) {
  const chunks = man.chunks.map((n) => [n, fs.readFileSync(path.join(CACHE, n), "utf8")]);
  const { factories } = evalChunks(chunks);
  const load = makeLoader(factories);
  const { parser, stats } = findModules(factories);
  return { ...bindExports(load(parser).ns, load(stats).ns), version: man.chunks.join(",") };
}

// Returns { parse, docStats, version, warning? } using cached chunks when fresh.
// Network down: a stale cache still serves. Cache unreadable: one re-fetch.
async function loadHemingway(refresh) {
  fs.mkdirSync(CACHE, { recursive: true });
  const manPath = path.join(CACHE, "manifest.json");
  let man = null;
  try { man = JSON.parse(fs.readFileSync(manPath, "utf8")); } catch { /* no cache */ }
  const cached = man && man.chunks.every((c) => fs.existsSync(path.join(CACHE, c)));
  if (cached && !refresh && Date.now() - man.checkedAt < CACHE_TTL_MS) {
    try { return readCache(man); } catch { /* corrupt or changed: re-fetch below */ }
  }
  let html;
  try { html = await get(`${BUNDLE_SITE}/`); } catch (e) {
    if (cached) { const r = readCache(man); r.warning = `offline, using bundle cached ${new Date(man.checkedAt).toISOString()}: ${e.message}`; return r; }
    throw e;
  }
  const chunkNames = [...new Set([...html.matchAll(/\/_next\/static\/chunks\/([\w.-]+\.js)/g)].map((m) => m[1]))];
  if (!chunkNames.length) throw new Error("no JS chunks in hemingwayapp.com HTML");
  // Chunk names are content hashes: an unchanged needed set means the cache holds.
  if (cached && man.chunks.every((c) => chunkNames.includes(c))) {
    try {
      const r = readCache(man);
      man.checkedAt = Date.now();
      fs.writeFileSync(manPath, JSON.stringify(man));
      return r;
    } catch { /* corrupt: re-download */ }
  }
  const all = await Promise.all(chunkNames.map(async (n) => [n, await get(`${BUNDLE_SITE}/_next/static/chunks/${n}`)]));
  const { factories, owner } = evalChunks(all);
  const { parser, stats } = findModules(factories);
  const used = new Set();
  const load = makeLoader(factories, used);
  bindExports(load(parser).ns, load(stats).ns);
  const need = [...new Set([...used].map((id) => owner.get(id)))].sort();
  for (const n of need) fs.writeFileSync(path.join(CACHE, n), all.find(([c]) => c === n)[1]);
  man = { chunks: need, checkedAt: Date.now(), fetchedAt: Date.now() };
  fs.writeFileSync(manPath, JSON.stringify(man));
  return readCache(man);
}

// Markdown and Slack markup out, prose in: what a reader sees, as plain text
// for the editor. Mentions become one neutral name so sentences stay whole.
function plain(text) {
  return text
    .replace(/^(```|~~~)[^\n]*\n[\s\S]*?^\1[^\n]*$/gm, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/!\[[^\]]*\]\([^)]*\)/g, "")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/<(?:https?|mailto):[^|>]+\|([^>]+)>/g, "$1")
    .replace(/<(?:https?|mailto):[^>]+>/g, "link")
    .replace(/<@[UW][A-Z0-9]+(?:\|[^>]+)?>/g, "Sam")
    .replace(/<#C[A-Z0-9]+\|([^>]+)>/g, "#$1")
    .replace(/<!(?:here|channel|everyone)>/g, "everyone")
    .replace(/(^|\s):[a-z0-9_+-]+:(?=\s|$|[.,!?])/gm, "$1")
    .replace(/`([^`\n]+)`/g, "$1")
    .replace(/^\s{0,3}#{1,6}\s+/gm, "")
    .replace(/^\s{0,3}>\s?/gm, "")
    .replace(/^\s*(?:[-*+\u2022]|\d+[.)])\s+/gm, "")
    .replace(/(\*\*|__)(?=\S)([^\n]*?\S)\1/g, "$2")
    .replace(/(^|[\s(])([*_~])(?=\S)([^\n*_~]*?\S)\2(?=[\s).,!?:;]|$)/gm, "$1$3")
    .replace(/^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/gm, "")
    .replace(/[ \t]+$/gm, "")
    .replace(/\n{3,}/g, "\n\n");
}

// ProseMirror's plain-text paste: one paragraph per run of line breaks.
function paragraphs(text) {
  const out = [];
  const re = /(?:\r\n?|\n)+/g;
  let last = 0, m;
  while ((m = re.exec(text))) { out.push([last, text.slice(last, m.index)]); last = m.index + m[0].length; }
  out.push([last, text.slice(last)]);
  return out;
}

async function direct(text, refresh) {
  const { parse, docStats, version, warning } = await loadHemingway(refresh);
  // The editor drops trailing line breaks on paste.
  text = text.replace(/(?:\r\n?|\n)+$/, "");
  const blocks = paragraphs(text).map(([off, t], i) => [off, parse({ blockId: `b${i}`, textContent: t }), t]);
  const doc = docStats(blocks.map(([, b]) => b), { readingLevelTarget: "NORMAL" });
  const flags = [];
  const counts = Object.fromEntries(Object.values(SUBTYPES).map((k) => [k, 0]));
  for (const [off, block, blockText] of blocks) {
    for (const s of block.children) {
      const r = s.stats.readability;
      if (r === "hard" || r === "veryHard") {
        const t = s.text + (s.endingPunctuation || "");
        flags.push({ kind: r === "hard" ? "hard" : "very-hard", subtype: null, text: t,
          start: off + s.offsetInBlock, end: off + s.offsetInBlock + t.length, grade: s.stats.readingLevel });
      }
      for (const is of s.issues || []) {
        const start = off + is.offsetInBlock;
        // Hemingway's own fixes. An edit can span past the flagged words ("just g" -> "G"),
        // so apply it and report what replaces the flagged text.
        const sug = (is.staticSuggestions || []).map((x) => {
          if (x.type === "omit") return "";
          const a = x.editStartOffset ?? is.offsetInBlock, b = x.editEndOffset ?? is.offsetInBlock + is.text.length;
          const lo = Math.min(a, is.offsetInBlock), hi = Math.max(b, is.offsetInBlock + is.text.length);
          return blockText.slice(lo, a) + (x.replacementText ?? x.label ?? "") + blockText.slice(b, hi);
        });
        const extra = sug.length ? { suggestion: sug.map((x) => x || "(delete)").join(" / ") } : {};
        if (SUBTYPES[is.subType]) {
          counts[SUBTYPES[is.subType]]++;
          flags.push({ kind: "weakener", subtype: SUBTYPES[is.subType], text: is.text, start, end: start + is.text.length, ...extra });
        } else if (is.subType === "complex") {
          flags.push({ kind: "simpler", subtype: null, text: is.text, start, end: start + is.text.length, ...extra });
        }
      }
    }
  }
  const order = { "very-hard": 0, hard: 1, weakener: 2, simpler: 3 };
  flags.sort((a, b) => order[a.kind] - order[b.kind] || a.start - b.start);
  const h = doc.highlights;
  return {
    paths: { client: "direct" }, bundle: version, ...(warning ? { bundleWarning: warning } : {}),
    grade: doc.readingLevel, words: doc.words, sentences: doc.sentences, paragraphs: doc.paragraphs,
    letters: doc.letters, characters: doc.characters, readingTimeSecs: Math.round(doc.readingTimeInSecs),
    veryHardSentences: h.veryHardSentences, hardSentences: h.hardSentences,
    // One span can carry two subtypes; the sidebar total counts spans.
    weakeners: new Set(flags.filter((f) => f.kind === "weakener").map((f) => `${f.start}:${f.end}`)).size, simplerAlternatives: h.complexWords,
    counts, flags,
  };
}

// --- Orca browser -----------------------------------------------------------

const TAB_FILE = path.join(CACHE, "tab.json");

function orca(args, timeout = 60000) {
  let out;
  try {
    out = execFileSync("orca", [...args, "--json"], { encoding: "utf8", timeout, maxBuffer: 64 << 20, stdio: ["ignore", "pipe", "pipe"] });
  } catch (e) {
    if (e.code === "ENOENT") throw new Error("orca CLI not found: the writing-issue check needs Orca's built-in browser");
    const body = String(e.stdout || "") || String(e.stderr || "") || String(e.message);
    throw new Error(`orca ${args[0]} failed: ${body.slice(0, 300)}`);
  }
  const j = JSON.parse(out);
  if (!j.ok) throw new Error(`orca ${args[0]}: ${JSON.stringify(j.error).slice(0, 300)}`);
  return j.result;
}

// Runs a page-side script as a background job in the tab and polls for it:
// one `orca eval` call times out after about 60 s.
async function evalJs(page, file, arg, timeoutMs) {
  const id = `j${Date.now()}${Math.random().toString(36).slice(2, 8)}`;
  const fn = fs.readFileSync(path.join(HERE, file), "utf8");
  orca(["eval", "--page", page, "--expression",
    `(() => { const J = (window.__nabJobs ||= {}); J[${JSON.stringify(id)}] = { done: false };
      Promise.resolve().then(() => (${fn})(${JSON.stringify(arg)}))
        .then((r) => { J[${JSON.stringify(id)}] = { done: true, r }; })
        .catch((e) => { J[${JSON.stringify(id)}] = { done: true, r: JSON.stringify({ error: String(e && e.message || e) }) }; });
      return "started"; })()`]);
  const deadline = Date.now() + timeoutMs;
  for (let wait = 500; Date.now() < deadline; wait = Math.min(wait * 1.5, 3000)) {
    await new Promise((res) => setTimeout(res, wait));
    const s = orca(["eval", "--page", page, "--expression",
      `(() => { const j = (window.__nabJobs || {})[${JSON.stringify(id)}]; if (!j) return JSON.stringify({ lost: true });
        if (j.done) { delete window.__nabJobs[${JSON.stringify(id)}]; } return JSON.stringify(j); })()`]).result;
    const j = JSON.parse(s);
    if (j.lost) throw new Error(`${file}: job lost (tab reloaded?)`);
    if (j.done) {
      const r = JSON.parse(j.r);
      if (r.error) throw new Error(`${file}: ${r.error}`);
      return r;
    }
  }
  throw new Error(`${file}: no result after ${Math.round(timeoutMs / 1000)} s`);
}

// A Hemingway editor tab. reuse=true picks up the tab a --keep-tab run left.
function openTab(reuse) {
  if (reuse) {
    try {
      const { page } = JSON.parse(fs.readFileSync(TAB_FILE, "utf8"));
      const tabs = orca(["tab", "list"]).tabs || [];
      if (tabs.some((t) => t.browserPageId === page && /hemingwayapp\.com/.test(t.url || ""))) return { page, reused: true };
    } catch { /* no saved tab */ }
  }
  const page = orca(["tab", "create", "--url", `${SITE}/`]).browserPageId;
  if (!page) throw new Error("orca tab create returned no page id");
  orca(["wait", "--page", page, "--selector", "div.ProseMirror"], 45000);
  return { page, reused: false };
}

function closeTab(page) {
  try { orca(["tab", "close", "--page", page]); } catch { /* already gone */ }
  try { if (JSON.parse(fs.readFileSync(TAB_FILE, "utf8")).page === page) fs.rmSync(TAB_FILE); } catch { /* none */ }
}

async function writingIssues(page, text) {
  const blocks = paragraphs(text.replace(/(?:\r\n?|\n)+$/, "")).map(([offset, t], i) => ({ id: `b${i}`, offset, text: t }));
  return evalJs(page, "hemingway-writing.js", { blocks, concurrency: 8 }, 600000);
}

async function browserScrape(text, nativeWriting = false) {
  // Own tab: the scrape rewrites the editor, so it never shares one.
  const { page } = openTab(false);
  try {
    const r = await evalJs(page, "hemingway-browser.js", { text: text.replace(/(?:\r\n?|\n)+$/, ""), nativeWriting }, nativeWriting ? 420000 : 120000);
    delete r.source;
    return r;
  } finally { closeTab(page); }
}

// --- output -----------------------------------------------------------------

function render(r) {
  const w = r.writingIssues ?? `n/a (${r.writingIssuesError || "not run"})`;
  const lines = [`paths: client=${r.paths.client} writingIssues=${r.paths.writingIssues ?? "none"}`,
    `grade ${r.grade} | ${r.words} words, ${r.sentences} sentences, ${r.paragraphs} paragraphs | very hard ${r.veryHardSentences}, hard ${r.hardSentences}, weakeners ${r.weakeners}, simpler ${r.simplerAlternatives}, writing issues ${w}`];
  if (r.maxGrade !== undefined) lines.push(`target: grade <= ${r.maxGrade}, no very hard sentences: ${r.pass ? "pass" : "fail"}`);
  if (r.fallbackReason) lines.push(`fallback: ${r.fallbackReason}`);
  for (const f of r.flags) {
    const type = f.kind === "weakener" ? f.subtype || "weakener" : f.kind;
    if (f.kind === "writing-issue") {
      lines.push(`writing-issue (${f.subtype}): ${JSON.stringify(f.text)} -> ${f.message || ""}${f.suggestion !== undefined ? ` | use: ${JSON.stringify(f.suggestion)}` : ""}`);
      continue;
    }
    const hint = f.suggestion ? `use: ${f.suggestion}` : HINTS[type] || "";
    lines.push(`${type}: ${JSON.stringify(f.text)}${f.grade !== undefined ? ` (grade ${f.grade})` : ""} -> ${hint}`);
  }
  return lines.join("\n") + "\n";
}

async function main() {
  const o = parseArgs(process.argv.slice(2));
  if (o.closeTab) {
    try { closeTab(JSON.parse(fs.readFileSync(TAB_FILE, "utf8")).page); } catch { /* no saved tab */ }
    return;
  }
  const input = fs.readFileSync(o.file === "-" ? 0 : o.file, "utf8");
  const text = o.raw ? input : plain(input);
  const t0 = Date.now();
  let r = null, clientErr = null;
  if (o.path !== "browser") {
    try { r = await direct(text, o.refresh); } catch (e) { clientErr = e; }
  }
  if (!r && o.path !== "direct") {
    try {
      r = { paths: { client: "browser" }, ...(await browserScrape(text, o.nativeWriting && o.path === "browser")) };
      if (clientErr) r.fallbackReason = `direct path failed: ${clientErr.message || clientErr}`;
    } catch (e) { clientErr = clientErr ? new Error(`${clientErr.message}; browser: ${e.message}`) : e; }
  }
  if (!r) { process.stdout.write(JSON.stringify({ error: String(clientErr?.message || clientErr) }) + "\n"); process.exit(3); }
  r.paths ??= { client: "direct" };
  r.paths.writingIssues = null;
  let partial = false;
  if (o.nativeWriting && r.paths.client === "browser") {
    r.paths.writingIssues = "browser-native";
    r.writingIssues = r.flags.filter((f) => f.kind === "writing-issue-native").length;
  } else if (o.path === "direct") {
    r.writingIssues = null;
    r.writingIssuesError = "skipped: --path direct (server AI check needs a browser-solved Turnstile token)";
  } else {
    let tab = null;
    try {
      tab = openTab(o.keepTab);
      const w = await writingIssues(tab.page, text);
      r.paths.writingIssues = "browser-api";
      r.writingIssues = w.issues.length;
      r.writingIssuesMs = w.ms;
      r.flags = [...r.flags, ...w.issues];
      if (w.errors.length) { r.writingIssuesErrors = w.errors; partial = true; }
    } catch (e) {
      r.writingIssues = null;
      r.writingIssuesError = String(e.message || e);
      partial = true;
    } finally {
      if (tab) {
        if (o.keepTab) fs.writeFileSync(TAB_FILE, JSON.stringify({ page: tab.page }));
        else closeTab(tab.page);
      }
    }
  }
  r.latencyMs = Date.now() - t0;
  if (o.maxGrade !== null) { r.maxGrade = o.maxGrade; r.pass = r.grade <= o.maxGrade && r.veryHardSentences === 0; }
  process.stdout.write(o.format === "json" ? JSON.stringify(r, null, 2) + "\n" : render(r));
  if (o.strict && (r.veryHardSentences > 0 || (o.maxGrade !== null && r.grade > o.maxGrade))) process.exit(1);
  if (partial) process.exit(4);
}

main();
