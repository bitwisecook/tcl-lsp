"""replay.py TCL: check `tcl diag` on each program of cases.json.

A case is [file, dialect, codes that must be given, codes that must not].
"""
import collections
import json
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).parent
right, wrong = collections.Counter(), collections.defaultdict(list)
for name, dialect, wanted, unwanted in json.loads((HERE / "cases.json").read_text()):
    run = subprocess.run(
        [sys.argv[1], "diag", "--json", "--dialect", dialect, HERE / "programs" / name],
        capture_output=True, text=True, timeout=60,
    )
    codes = set(re.findall(r'"code":\s*"([A-Z]\d+)"', run.stdout))
    bad = [f"no {c}" for c in wanted if c not in codes] + [c for c in unwanted if c in codes]
    if run.returncode not in (0, 1):
        bad.append(f"exit {run.returncode}")
    issue = name.split("-")[0]
    right[issue] += not bad
    if bad:
        wrong[issue].append(f"{name}: {', '.join(bad)}")
for issue in sorted(right):
    print(f"#{issue}: {right[issue]} right, {len(wrong[issue])} wrong", *wrong[issue], sep="\n    ")
