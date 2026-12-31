"""Calibrates characters per token, and prices the fixed start of each session."""
import json, os, glob, statistics as st, sys
from collections import defaultdict
from multiprocessing import Pool
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from token_reach import price, text_of
def one(path):
    seq, last, pend, ratios = [], None, 0, []
    big = defaultdict(int)
    for raw in open(path, encoding="utf-8", errors="replace"):
        try: o = json.loads(raw)
        except ValueError: continue
        m = o.get("message")
        if not isinstance(m, dict): continue
        if o.get("type") == "assistant" and m.get("usage"):
            u = m["usage"]
            ctx = sum(u.get(k) or 0 for k in ("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"))
            if m.get("id") == last: seq[-1] = (ctx, u, price(m.get("model")), m.get("model")); continue
            if seq and pend > 20000:
                d = ctx - seq[-1][0] - (seq[-1][1].get("output_tokens") or 0)
                if d > 2000: ratios.append((m.get("model"), pend / d))
            last = m.get("id"); seq.append((ctx, u, price(m.get("model")), m.get("model"))); pend = 0
        elif o.get("type") == "user" and isinstance(m.get("content"), list):
            for b in m["content"]:
                if isinstance(b, dict) and b.get("type") == "tool_result":
                    n = len(text_of(b.get("content"))); pend += n
    kind = "subagent" if "subagents" in path else "main"
    if not seq: return None
    base = seq[0][0]; tot = fix = 0.0; mod = defaultdict(float)
    for ctx, u, p, name in seq:
        cw, cr, i, out = (u.get(k) or 0 for k in ("cache_creation_input_tokens", "cache_read_input_tokens", "input_tokens", "output_tokens"))
        h1 = (u.get("cache_creation") or {}).get("ephemeral_1h_input_tokens") or 0
        inp = p * (i + 1.25 * (cw - h1) + 2 * h1 + 0.1 * cr); c = inp + 5 * p * out
        tot += c; mod[name] += c
        if ctx: fix += inp * min(1, base / ctx) if cr < base * .5 else p * .1 * base
    return kind, tot, fix, base, len(seq), max(s[0] for s in seq), ratios, dict(mod)
if __name__ == "__main__":
    fs = glob.glob(os.path.expanduser("~/.claude/projects/**/*.jsonl"), recursive=True)
    with Pool(8) as p: rs = [r for r in p.imap_unordered(one, fs, 4) if r]
    by = defaultdict(list)
    for r in rs:
        for m, x in r[6]: by[m].append(x)
    for m, x in by.items(): print(f"chars/token {m}: median {st.median(x):.2f}  n={len(x)}")
    for k in ("main", "subagent"):
        s = [r for r in rs if r[0] == k]; T = sum(r[1] for r in s)
        print(f"{k}: first-call context median {st.median(r[3] for r in s):,.0f} tok; peak median {st.median(r[5] for r in s):,.0f}; calls median {st.median(r[4] for r in s)}; that fixed start = {sum(r[2] for r in s)/T:.1%} of cost")
    mod = defaultdict(float)
    for r in rs:
        for a, b in r[7].items(): mod[a] += b
    T = sum(mod.values()); print({a: f"{b/T:.1%}" for a, b in sorted(mod.items(), key=lambda x: -x[1])})
