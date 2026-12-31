"""Main sessions per ISO week: cost, share above 400k, largest context, compactions; replay from a start date."""
import glob, json, os, re, sys, datetime as D
from collections import defaultdict
from multiprocessing import Pool
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from token_reach import price
def one(path):
    g = defaultdict(lambda: [0.0, 0.0, 0, 0, 0.0]); seen = {}
    for raw in open(path, encoding="utf-8", errors="replace"):
        try: o = json.loads(raw)
        except ValueError: continue
        ts = o.get("timestamp")
        if not ts: continue
        w = D.date.fromisoformat(ts[:10]); w = str(w - D.timedelta(days=w.weekday()))
        if o.get("subtype") == "compact_boundary":
            g[w][3] += 1; t = (o.get("compactMetadata") or {}).get("trigger"); g[w, t][3] += 1
        m = o.get("message")
        if o.get("type") == "assistant" and isinstance(m, dict) and m.get("usage") and price(m.get("model")): seen[m["id"]] = (w, m)
    for w, m in seen.values():
        u = m["usage"]; cw, cr, i, out = (u.get(k) or 0 for k in ("cache_creation_input_tokens", "cache_read_input_tokens", "input_tokens", "output_tokens"))
        h1 = (u.get("cache_creation") or {}).get("ephemeral_1h_input_tokens") or 0
        p = price(m["model"]); c = p * (i + 1.25 * (cw - h1) + 2 * h1 + .1 * cr + 5 * out); ctx = i + cw + cr
        x = g[w]; x[0] += c; x[1] += c * (ctx > 400_000); x[2] = max(x[2], ctx)
        for cap in (200_000,): x[4] += p * .1 * max(0, ctx - cap) if cr > cw else 0
    return dict(g)
if __name__ == "__main__":
    P = os.path.expanduser("~/.claude/projects/")
    fs = [f for f in glob.glob(P + "**/*.jsonl", recursive=True) if "subagents" not in f and re.search(sys.argv[1], f[len(P):].split("/")[0])]
    g = defaultdict(lambda: [0.0, 0.0, 0, 0, 0.0])
    with Pool(6) as p:
        for r in p.imap_unordered(one, fs):
            for k, v in r.items():
                x = g[k]; x[0] += v[0]; x[1] += v[1]; x[2] = max(x[2], v[2]); x[3] += v[3]; x[4] += v[4]
    for k in sorted((k for k in g if isinstance(k, str))):
        x = g[k]; print(f"{k} ~${x[0]/1e6:6,.0f}  above 400k {x[1]/max(x[0],1):.0%}  max ctx {x[2]/1e3:.0f}k  carried above 200k {x[4]/max(x[0],1):.0%}  compactions {x[3]}", {t[1]: g[t][3] for t in g if isinstance(t, tuple) and t[0] == k})
