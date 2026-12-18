#!/usr/bin/env python3
import json, collections
r = json.load(open("results/lsp.json")); cli = json.load(open("results/table.json"))
S = ("S100", "S101", "S102")
tab = {(x["bin"], x["lang"], x["id"]): x["diags"] for x in r}
ids = sorted({x["id"] for x in r})
bad = [x for x in r if x["diags"] is None]; print("failed runs:", len(bad))
print("positions: LSP 0-based line0:col0; CLI 1-based line1:col1 -> LSP == CLI-1 on both axes expected")
mism = 0
for i in ids:
    for lang in ("tcl8.6", "tcl9.0"):
        for b in ("base", "fixed"):
            d = tab.get((b, lang, i))
            if d is None: continue
            l = sorted((x[0] + 1, x[1] + 1, x[3]) for x in d if x[3] in S)
            ckey = f"{b}|{lang}|{i}"
            c = sorted((x[0], x[1], x[3]) for x in cli[ckey] if x[3] in S) if ckey in cli else None
            if c is not None and c != l:
                mism += 1; print("CLI/LSP MISMATCH", i, lang, b, "cli", c, "lsp(+1)", l)
        db = tab.get(("base", lang, i)); df = tab.get(("fixed", lang, i))
        if db is None or df is None: continue
        sb = sorted((x[0], x[1], x[3]) for x in db if x[3] in S); sf = sorted((x[0], x[1], x[3]) for x in df if x[3] in S)
        if sb != sf: print(f"CHANGED {i} {lang}: base(0-based) {sb} -> fixed {sf}")
print("cli/lsp mismatches:", mism)
tot = collections.Counter()
for (b, lang, i), d in tab.items():
    if d is None: continue
    for x in d:
        if x[3] in S: tot[(b, lang, x[3])] += 1
for k in sorted(tot): print(k, tot[k])
