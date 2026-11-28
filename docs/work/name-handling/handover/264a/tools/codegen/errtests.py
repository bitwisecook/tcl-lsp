#!/usr/bin/env python3
"""Map compiler errors (applyfix output on stdin is not enough; reads the
error file) to the enclosing #[test] fn or helper item.
usage: errtests.py ERRFILE"""
import re
import sys
from collections import defaultdict

sys.path.insert(0, __file__.rsplit("/", 1)[0])
import rsitems  # noqa: E402

ROOT = "/home/user/tcl-lsp/"
errs = open(sys.argv[1]).read()
locs = defaultdict(list)
for m in re.finditer(r"^(error[^\n]*)\n\s*--> ([^:]+):(\d+):\d+", errs, re.M):
    locs[m.group(2)].append((int(m.group(3)), m.group(1)))

for f, ls in sorted(locs.items()):
    text = open(ROOT + f).read()
    # line offsets
    starts = [0]
    for i, c in enumerate(text):
        if c == "\n":
            starts.append(i + 1)
    its = rsitems.items(text)
    hit = defaultdict(set)
    for line, msg in ls:
        off = starts[line - 1]
        for s, e, t in its:
            if s <= off < e:
                name = rsitems.test_name(t) or ("helper:" + str(rsitems.item_name(t)[1]))
                short = re.sub(r"error\[E\d+\]: ", "", msg)
                short = re.sub(r" of struct `CodegenCtx` is private| is private", "", short)
                hit[name].add(short)
                break
    print(f"== {f}")
    for n, ms in hit.items():
        print(f"  {n}: {'; '.join(sorted(ms))}")
