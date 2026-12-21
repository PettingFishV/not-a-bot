// Page-side writing-issue check for hemingwayapp.com. hemingway.mjs runs it
// as `(<this file>)(args)` in an Orca browser tab on the editor page.
// Each paragraph is one POST /api/editor/writing-feedback, the same request
// the editor makes. Every request needs a fresh single-use Cloudflare
// Turnstile token; the page's own Turnstile solves a hidden widget per
// request, so several paragraphs run at once.
// args: { blocks: [{ id, offset, text }], concurrency }
// Returns a JSON string: { issues: [...], errors: [...], ms }
async ({ blocks, concurrency = 6 }) => {
  const t0 = performance.now();
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 50 && !(window.turnstile && window.turnstile.render); i++) await sleep(200);
  if (!window.turnstile) return JSON.stringify({ error: "turnstile not loaded" });
  // The editor's widget site key, read from its challenge iframe request.
  const siteKey = (() => {
    for (const e of performance.getEntriesByType("resource")) {
      const m = e.name.match(/\/(0x4[\w-]{18,30})\//);
      if (m) return m[1];
    }
    return null;
  })() || "0x4AAAAAAA0VwpWMVcM8F3q2";
  // Policy versions the server checks; the editor reads them from its policy action.
  let styleGuideRevision = "[2,null,0]", writingIssueCatalogVersion = 2;
  const box = document.createElement("div");
  box.style.cssText = "position:fixed;left:-10000px;top:0;width:300px";
  document.body.appendChild(box);
  const token = () => new Promise((resolve, reject) => {
    const el = document.createElement("div");
    box.appendChild(el);
    let id;
    const done = (fn, v) => { try { window.turnstile.remove(id); } catch {} el.remove(); fn(v); };
    const timer = setTimeout(() => done(reject, new Error("turnstile timeout")), 30000);
    id = window.turnstile.render(el, {
      sitekey: siteKey,
      callback: (t) => { clearTimeout(timer); done(resolve, t); },
      "error-callback": (c) => { clearTimeout(timer); done(reject, new Error(`turnstile error ${c}`)); return true; },
    });
  });
  const context = blocks.map((b, i) => ({ id: b.id, position: i, text: b.text }));
  const issues = [], errors = [], failed = [];
  const one = async (b, last) => {
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        const body = {
          blockId: b.id, blockType: "paragraph", contextBlocks: context, documentType: "unknown",
          passContext: { dirtySentenceIndices: [], reason: "initial_scan" },
          previousSnapshot: { activeIssues: [], dismissedIssues: [], protectedSpans: [], text: b.text },
          text: b.text, timestamp: Date.now(), styleGuideRevision, writingIssueCatalogVersion,
          token: await token(),
        };
        const r = await fetch("/api/editor/writing-feedback", {
          method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
        });
        const j = await r.json().catch(() => ({}));
        if (r.status === 409 && j.code === "writing_feedback_stale_style_guide") {
          if (j.styleGuideRevision) styleGuideRevision = j.styleGuideRevision;
          if (j.writingIssueCatalogVersion) writingIssueCatalogVersion = j.writingIssueCatalogVersion;
          continue;
        }
        if (r.status !== 200) throw new Error(`HTTP ${r.status} ${JSON.stringify(j).slice(0, 200)}`);
        if (j.styleGuideRevision) styleGuideRevision = j.styleGuideRevision;
        for (const is of j.issues || []) {
          issues.push({
            kind: "writing-issue", subtype: is.categoryId, text: is.text,
            start: b.offset + is.startOffset, end: b.offset + is.endOffset,
            message: is.reasoning, resolution: is.resolutionType,
            ...(is.suggestedRewrite !== undefined ? { suggestion: is.suggestedRewrite } : {}),
          });
        }
        return;
      } catch (e) {
        if (attempt === 1) (last ? errors : failed).push({ block: b, error: String(e.message || e) });
      }
    }
  };
  const queue = blocks.filter((b) => b.text.trim());
  await Promise.all(Array.from({ length: Math.min(concurrency, queue.length) }, async () => {
    while (queue.length) await one(queue.shift());
  }));
  // Turnstile sometimes stalls for a minute on long documents; retry those paragraphs one at a time.
  for (const f of failed) { await sleep(2000); await one(f.block, true); }
  for (const e of errors) e.block = e.block.id;
  box.remove();
  issues.sort((a, b) => a.start - b.start);
  return JSON.stringify({ issues, errors, ms: Math.round(performance.now() - t0) });
}
