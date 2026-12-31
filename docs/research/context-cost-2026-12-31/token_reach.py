"""How much of real Claude Code cost could each token-saving idea reach?
Read-only over ~/.claude/projects. Weights are relative to one input token."""
import json, os, re, sys, glob
from collections import defaultdict
from multiprocessing import Pool
CPT = 2.37  # characters per token: median measured by token_prefix.py
PRICE = {"fable": 10, "opus": 5, "sonnet": 3, "haiku": 1}
RTK = re.compile(r"^(git|gh|cargo|npm|npx|pnpm|vitest|jest|tsc|pytest|go|ls|tree|find|grep|rg|diff|docker|kubectl|eslint|oxlint|playwright)\b")
def price(m): return next((v for k, v in PRICE.items() if k in (m or "")), 0)
def text_of(c):
    if isinstance(c, str): return c
    return "".join(b.get("text", "") for b in c or [] if isinstance(b, dict))
def first_cmd(c):
    c = c.strip()
    while True:
        m = re.match(r"^(cd\s+[^;&\n]+(&&|;|\n)\s*|unset\s+\w+\s*(&&|;)\s*|export\s+\S+\s*(&&|;)\s*|\w+=\S*\s+|#[^\n]*\n\s*)", c)
        if not m: return c
        c = c[m.end():]
def classify(name, inp, txt):
    lines = txt.count("\n") + 1
    if name == "Read":
        if inp.get("offset") or inp.get("limit"): return "Read: range"
        return "Read: whole >350 lines" if lines > 350 else "Read: whole <=350 lines"
    if name in ("Bash", "PowerShell"):
        c = first_cmd(inp.get("command", ""))
        if re.match(r"^(cat|less|more|head|tail|Get-Content)\b", c) and "|" not in c:
            return "Shell: cat >350 lines" if lines > 350 else "Shell: cat/head <=350"
        if re.match(r"^(sed -n|awk)\b", c): return "Shell: sed range"
        if RTK.match(c):
            return "Shell: rtk command, piped" if "|" in c else "Shell: rtk command, plain"
        return "Shell: other"
    if name in ("Grep", "Glob"): return "Grep/Glob"
    if name in ("Agent", "Task"): return "Agent report"
    if name in ("Edit", "Write", "MultiEdit"): return "Edit/Write result"
    return "Other tool"
def one(path):
    calls, idx, uses, results, compacts, entry = [], {}, {}, [], [], None
    edited = set()
    try:
        for raw in open(path, encoding="utf-8", errors="replace"):
            try: o = json.loads(raw)
            except ValueError: continue
            entry = entry or o.get("entrypoint")
            if o.get("subtype") == "compact_boundary": compacts.append(len(calls))
            m = o.get("message")
            if not isinstance(m, dict): continue
            if o.get("type") == "assistant":
                u, mid = m.get("usage"), m.get("id")
                if u and mid:
                    if mid not in idx: idx[mid] = len(calls); calls.append(None)
                    calls[idx[mid]] = (mid, price(m.get("model")), u)
                for b in m.get("content") or []:
                    if isinstance(b, dict) and b.get("type") == "tool_use":
                        i = b.get("input") or {}
                        uses[b["id"]] = (b["name"], i)
                        if b["name"] in ("Edit", "Write", "MultiEdit"): edited.add(i.get("file_path"))
            elif o.get("type") == "user" and isinstance(m.get("content"), list):
                for b in m["content"]:
                    if isinstance(b, dict) and b.get("type") == "tool_result":
                        n, i = uses.get(b.get("tool_use_id"), ("?", {}))
                        t = text_of(b.get("content"))
                        results.append((len(calls), classify(n, i, t), len(t), i.get("file_path")))
    except OSError: return None
    tot = defaultdict(float); w = []; miss = []
    for mid, p, u in calls:
        cc = u.get("cache_creation") or {}
        cw = u.get("cache_creation_input_tokens") or 0
        h1 = cc.get("ephemeral_1h_input_tokens") or 0
        wr = (1.25 * (cw - h1) + 2 * h1) / cw if cw else 1.25
        cr, inp, out = u.get("cache_read_input_tokens") or 0, u.get("input_tokens") or 0, u.get("output_tokens") or 0
        tot["input"] += p * inp; tot["write"] += p * cw * wr; tot["read"] += p * 0.1 * cr; tot["output"] += p * 5 * out
        w.append(p * wr); miss.append(cr < (cw + inp))
    n = len(calls); cat = defaultdict(lambda: [0, 0, 0.0])
    # suffix sum of the price to carry one token through call j
    carry = [0.0] * (n + 1)
    for j in range(n - 1, -1, -1): carry[j] = carry[j + 1] + (w[j] if miss[j] else calls[j][1] * 0.1)
    for k, c, size, fp in results:
        if k >= n: continue
        end = next((x for x in compacts if x > k), n)
        cost = size / CPT * (w[k] + carry[min(k + 1, n)] - carry[max(end, min(k + 1, n))])
        if c == "Read: whole >350 lines" and fp in edited: c += ", later edited"
        r = cat[c]; r[0] += 1; r[1] += size; r[2] += cost
    kind = "subagent" if "subagents" in path else ("headless" if (entry or "").startswith("sdk") else "interactive")
    return kind, dict(tot), {k: v for k, v in cat.items()}, n, [c[0] for c in calls]
if __name__ == "__main__":
    fs = sorted(glob.glob(os.path.expanduser("~/.claude/projects/**/*.jsonl"), recursive=True), key=os.path.getsize, reverse=True)
    with Pool(8) as p: rs = [r for r in p.imap_unordered(one, fs, 4) if r]
    ids = [i for r in rs for i in r[4]]
    print(f"files {len(rs)}  calls {len(ids)}  ids seen in more than one file {1-len(set(ids))/len(ids):.1%}")
    for kind in ("ALL", "interactive", "headless", "subagent"):
        sel = [r for r in rs if kind in ("ALL", r[0])]
        t, cat = defaultdict(float), defaultdict(lambda: [0, 0, 0.0])
        for r in sel:
            for k, v in r[1].items(): t[k] += v
            for k, v in r[2].items():
                for q in range(3): cat[k][q] += v[q]
        T = sum(t.values())
        if not T: continue
        print(f"\n== {kind}: {len(sel)} files, {sum(r[3] for r in sel)} calls, ~${T/1e6:,.0f}  " + "  ".join(f"{k} {v/T:.1%}" for k, v in t.items()))
        for k, v in sorted(cat.items(), key=lambda x: -x[1][2]):
            print(f"  {v[2]/T:6.2%} of cost  {v[0]:>7.0f} results  {v[1]/v[0]/1000:6.1f}k chars avg  {k}")
