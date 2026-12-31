"""Subagent cost per week and model, with the model asked in the Agent call. Read-only."""
import glob, json, os, re, sys, datetime as D
from collections import defaultdict, Counter
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from token_reach import price
P = os.path.expanduser("~/.claude/projects/"); g = defaultdict(float); ask = Counter()
for f in glob.glob(P + "**/*.jsonl", recursive=True):
    if not re.search(sys.argv[1], f[len(P):].split("/")[0]) or os.path.getmtime(f) < D.datetime(2026, 12, 7).timestamp(): continue
    sub, seen = "subagents" in f, {}
    for raw in open(f, encoding="utf-8", errors="replace"):
        if '"usage"' not in raw: continue
        o = json.loads(raw); m = o.get("message") or {}; ts = o.get("timestamp", "")
        if o.get("type") != "assistant" or ts < "2026-12-07": continue
        d = D.date.fromisoformat(ts[:10]); w = str(d - D.timedelta(days=d.weekday()))
        for b in m.get("content") or []:
            if b.get("type") == "tool_use" and b["name"] in ("Agent", "Task"): ask[w, b["input"].get("model") or "none", b["input"].get("subagent_type") or "default"] += 1
        if sub: seen[m["id"]] = (w, m)
    for w, m in seen.values():
        u = m["usage"]; cw, cr, i, out = (u.get(k) or 0 for k in ("cache_creation_input_tokens", "cache_read_input_tokens", "input_tokens", "output_tokens"))
        g[w, m["model"]] += price(m["model"]) * (i + 1.25 * cw + .1 * cr + 5 * out) / 1e6
for k, v in sorted(g.items()): print(k, f"~${v:,.0f}")
print("model asked in the call:"); [print(" ", k, n) for k, n in sorted(ask.items())]
