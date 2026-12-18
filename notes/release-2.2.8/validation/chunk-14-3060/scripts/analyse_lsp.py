#!/usr/bin/env python3
"""LSP subset scoring and base-vs-fixed diff. Usage: analyse_lsp.py RESULTS > lsp-summary"""
import json, sys, collections
res = sys.argv[1]
O = json.load(open(f"{res}/oracle.json")); F = json.load(open(f"{res}/lsp-fixed.json")); B = json.load(open(f"{res}/lsp-base.json"))
def errs(r): return [x for x in r["diags"] if x[2] == "error"]
def sc(r, o): return {(0,0):"AGREE_CLEAN",(1,1):"AGREE_ERR",(1,0):"FALSE_POS",(0,1):"MISS"}[(int(bool(errs(r))), int(o["status"]!="ok"))]
tab = {b: collections.defaultdict(collections.Counter) for b in ("fixed","base")}
chg = []
for n in sorted(F):
    for d in F[n]:
        o = O[n+".tcl"][d[3:]]
        sf, sb = sc(F[n][d], o), sc(B[n][d], o)
        tab["fixed"][d][sf]+=1; tab["base"][d][sb]+=1
        if F[n][d]["diags"] != B[n][d]["diags"]:
            chg.append((n,d,sb,sf,[(x[3],x[0],x[1]) for x in errs(B[n][d])],[(x[3],x[0],x[1]) for x in errs(F[n][d])],o["status"]))
C=["AGREE_CLEAN","AGREE_ERR","FALSE_POS","MISS"]
print("| binary | dialect | "+" | ".join(C)+" | total |\n|---|---|---|---|---|---|---|")
for b in ("fixed","base"):
    for d in ("tcl8.6","tcl9.0"):
        c=tab[b][d]; print(f"| {b} | {d} | "+" | ".join(str(c[k]) for k in C)+f" | {sum(c.values())} |")
print("\nLSP rows whose settled diagnostics differ base->fixed:",len(chg))
for c in chg:
    if c[1]=="tcl9.0": print(c)
