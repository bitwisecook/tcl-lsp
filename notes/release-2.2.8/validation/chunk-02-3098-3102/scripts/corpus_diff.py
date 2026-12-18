#!/usr/bin/env python3
"""corpus_diff.py A.json B.json OUT.tsv : new (in B not A) and lost (in A not B) active W210 rows, matched on (file, line, col, var)."""
import json, sys
a, b, out = sys.argv[1:4]
A = json.load(open(a)); B = json.load(open(b))
def rows(d):
    s = set()
    for f, rs in d["results"].items():
        for r in rs:
            if r["kind"] == "active": s.add((f.split("::", 1)[1], r["line1"], r["col1"], r["var"]))
    return s
both = set(A["results"]) & set(B["results"])
ra = {r for r in rows(A) if f"x::{r[0]}" or True}; rb = rows(B)
files_a = {f.split("::",1)[1] for f in A["results"]}; files_b = {f.split("::",1)[1] for f in B["results"]}
common = files_a & files_b
ra = {r for r in ra if r[0] in common}; rb = {r for r in rb if r[0] in common}
new = sorted(rb - ra); lost = sorted(ra - rb)
with open(out, "w") as f:
    f.write(f"# {A['label']} -> {B['label']}; common files {len(common)}; rows {A['label']}={len(ra)} {B['label']}={len(rb)}\nkind\tfile\tline1\tcol1\tvar\n")
    for r in new: f.write("NEW\t" + "\t".join(map(str, r)) + "\n")
    for r in lost: f.write("LOST\t" + "\t".join(map(str, r)) + "\n")
print(A["label"], "->", B["label"], "common", len(common), "rows", len(ra), len(rb), "new", len(new), "lost", len(lost))
