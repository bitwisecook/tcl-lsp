"""Summarise frames.json per tracker entry; list rows that differ."""
import collections, json, sys
d = json.load(open(sys.argv[1]))
rows = d if isinstance(d, list) else next(v for k, v in d.items() if isinstance(v, list) and v and "match" in json.dumps(v[0]))
n = collections.defaultdict(lambda: [0, 0])
bad = []
for r in rows:
    key = r.get("finding") or r.get("case") or r.get("id") or r.get("fixture")
    eng = [e for e in ("tclvm", "standalone") if e in r] or [r.get("engine", "?")]
    ok = r.get("match", r.get("matches"))
    if isinstance(ok, dict):
        eng = [e for e, m in ok.items() if not m]
        ok = not eng
    n[key][1] += 1
    n[key][0] += bool(ok)
    if not ok:
        bad.append((key, r.get("patchlevel") or r.get("release"), r.get("entry"), eng))
for k, (a, b) in n.items():
    print(f"{k}: {a}/{b}")
print(*bad, sep="\n")
