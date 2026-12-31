"""Main sessions: cost by context size, cache rewrites after a pause, and a replay with a lower compaction limit."""
import glob, json, os, re, sys, statistics as st
from collections import defaultdict
from multiprocessing import Pool
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from token_reach import price
CAPS = (150_000, 200_000, 250_000, 300_000, 367_000)
SINCE = sys.argv[2] if len(sys.argv) > 2 else ""
def one(path):
    seq, last, prompts, comp, ts0, ts1, pre = [], None, 0, 0, None, None, []
    for raw in open(path, encoding="utf-8", errors="replace"):
        try: o = json.loads(raw)
        except ValueError: continue
        ts = o.get("timestamp")
        if ts and ts[:10] < SINCE: continue
        if ts: ts0 = ts0 or ts; ts1 = ts
        if o.get("subtype") == "compact_boundary":
            comp += 1; pre.append((o.get("compactMetadata") or {}).get("preTokens") or 0)
        m = o.get("message")
        if not isinstance(m, dict): continue
        if o.get("type") == "user" and not o.get("isMeta") and (o.get("origin") or {}).get("kind") in (None, "human"):
            c = m.get("content")
            if isinstance(c, str) or (isinstance(c, list) and not any(isinstance(b, dict) and b.get("type") == "tool_result" for b in c)): prompts += 1
        if o.get("type") == "assistant" and m.get("usage") and price(m.get("model")):
            u = m["usage"]; cw, cr, i, out = (u.get(k) or 0 for k in ("cache_creation_input_tokens", "cache_read_input_tokens", "input_tokens", "output_tokens"))
            h1 = (u.get("cache_creation") or {}).get("ephemeral_1h_input_tokens") or 0
            row = (cr + cw + i, cr, cw, i, out, price(m["model"]), (1.25 * (cw - h1) + 2 * h1) / cw if cw else 1.25)
            if m.get("id") == last: seq[-1] = row
            else: seq.append(row)
            last = m.get("id")
    if not seq: return None
    tot = out_c = rew = 0.0; bucket = defaultdict(float); prev = seq[0][0]
    drops = [b[0] for a, b in zip(seq, seq[1:]) if b[0] < .6 * a[0]]
    after = min(st.median(drops), 140_000) if drops else min(prev, 60_000) + 25_000
    sims = {c: 0.0 for c in CAPS}; cur = {c: 0 for c in CAPS}; ncomp = {c: 0 for c in CAPS}
    for n, (ctx, cr, cw, i, out, p, w) in enumerate(seq):
        cost = p * (i + w * cw + .1 * cr + 5 * out); tot += cost; out_c += p * 5 * out
        bucket[min(ctx // 100_000, 9)] += cost
        miss = n and cr < .5 * prev and ctx > .7 * prev
        if miss: rew += p * w * max(0, cw - max(0, ctx - prev))
        for c in CAPS:
            d = ctx if n == 0 else (ctx - prev if ctx > .6 * prev else 0)  # a real compaction adds no growth
            before = cur[c]; cur[c] = min(ctx, c) if n == 0 else before + d
            sims[c] += p * (5 * out + (w * cur[c] if miss or n == 0 else .1 * before + w * max(0, cur[c] - before)))
            if cur[c] > c:
                sims[c] += p * (.1 * cur[c] + 5 * 8000 + w * after); cur[c] = after; ncomp[c] += 1
        prev = ctx
    return path, tot, out_c, rew, dict(bucket), len(seq), sum(s[0] for s in seq) / len(seq), max(s[0] for s in seq), prompts, comp, pre, ts0, ts1, sims, ncomp, after
if __name__ == "__main__":
    P = os.path.expanduser("~/.claude/projects/"); pat = sys.argv[1]
    fs = [f.replace("\\", "/") for f in glob.glob(P + "**/*.jsonl", recursive=True)]
    fs = [f for f in fs if "subagents" not in f and re.search(pat, f.split("/projects/")[1].split("/")[0])]
    with Pool(6) as p: rs = sorted((r for r in p.imap_unordered(one, fs, 1) if r), key=lambda r: -r[1])
    T = sum(r[1] for r in rs)
    print(f"{len(rs)} main sessions ~${T/1e6:,.0f}; output {sum(r[2] for r in rs)/T:.1%}; cache rewritten after a pause {sum(r[3] for r in rs)/T:.1%}")
    b = defaultdict(float)
    for r in rs:
        for k, v in r[4].items(): b[k] += v
    print("cost by context size:", {f"{k}00-{k+1}00k" if k < 9 else "900k+": f"{v/T:.1%}" for k, v in sorted(b.items())})
    for c in CAPS: print(f"replay, compact at {c//1000}k: cost {sum(r[13][c] for r in rs)/T-1:+.1%}, {sum(r[14][c] for r in rs)} compactions (real {sum(r[9] for r in rs)})")
    print(f"context right after a compaction, median: {st.median(r[15] for r in rs)/1e3:.0f}k")
    # check of the replay itself: no cap must land near the real cost
    for r in rs[:14]:
        print(f"${r[1]/1e6:7,.0f} calls {r[5]:>6} ctx avg {r[6]/1e3:4.0f}k max {r[7]/1e3:4.0f}k prompts {r[8]:>5} compactions {r[9]:>3} at ~{(sum(r[10])/len(r[10]) if r[10] else 0)/1e3:.0f}k rewrite {r[3]/r[1]:.0%} {str(r[11])[:10]}..{str(r[12])[:10]} {r[0].split('/projects/')[1][:70]}")
