#!/usr/bin/env python3
import json, collections
ch = collections.defaultdict(dict)
for l in open("results/corpus.jsonl"):
    x = json.loads(l); ch[(x["set"], x["chunk"])][x["bin"]] = x
planned = collections.Counter()
for l in open("results/corpus_files.txt"):
    n, f = l.rstrip("\n").split("\t"); planned[n] += 1
cov = collections.Counter(); tot = collections.defaultdict(collections.Counter); new = []; lost = []
for (s, k), d in ch.items():
    if "base" not in d or "fixed" not in d: continue
    cov[s] += d["base"]["nfiles"]
    b = {r[0]: [tuple(x) for x in r[1]] for r in d["base"]["rows"]}; f = {r[0]: [tuple(x) for x in r[1]] for r in d["fixed"]["rows"]}
    for fn in b:
        for x in b[fn]: tot[(s, "base")][x[3]] += 1
        for x in f.get(fn, []): tot[(s, "fixed")][x[3]] += 1
        cb, cf = collections.Counter(b[fn]), collections.Counter(f.get(fn, []))
        for x in (cb - cf).elements(): lost.append((s, fn, x))
        for x in (cf - cb).elements(): new.append((s, fn, x))
print("set\tfiles_compared/planned\tbase S100/S101/S102\tfixed S100/S101/S102")
for s in planned:
    g = lambda w: "/".join(str(tot[(s, w)][c]) for c in ("S100", "S101", "S102"))
    print(f"{s}\t{cov[s]}/{planned[s]}\t{g('base')}\t{g('fixed')}")
print("TOTAL files compared:", sum(cov.values()), "of", sum(planned.values()))
print("NEW (in fixed, not base):", len(new)); [print("  NEW", s, fn.replace("/home/user/tcl-lsp/tmp/", ""), x[:2], x[3], x[4][:70]) for s, fn, x in new]
print("LOST (in base, not fixed):", len(lost), collections.Counter(x[3] for _, _, x in lost))
for s, fn, x in lost: print("  LOST", s, fn.replace("/home/user/tcl-lsp/tmp/", ""), f"{x[0]}:{x[1]}", x[3], x[4][:70])
