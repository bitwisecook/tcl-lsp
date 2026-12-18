#!/usr/bin/env python3
"""run_lsp.py OUT.jsonl [--budget SECS] id1 id2 ... : settled publishDiagnostics via tcl_probe.py lsp diagnostics --settle.
Resumable (appends to OUT.jsonl, skips finished jobs). Languages tcl8.6 and tcl9.0; positions recorded 0-based (LSP line0/col0)."""
import json, subprocess, sys, os, shutil, time
from concurrent.futures import ThreadPoolExecutor
ROOT = "/home/user/audit/notes/release-2.2.8/validation/chunk-14-940"
BIN = "/tmp/claude-0/s/252694261972/scratchpad/v940/bin"
PROBE = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
out = sys.argv[1]; args = sys.argv[2:]
budget = 500
if args and args[0] == "--budget": budget = int(args[1]); args = args[2:]
ids = args; t0 = time.time()
sub = f"{ROOT}/lsp-subset"; os.makedirs(sub, exist_ok=True)
for i in ids:
    src = f"{ROOT}/part1-cases/{i}.tcl"
    if not os.path.exists(src): src = f"{ROOT}/fixtures/{i}.tcl"
    shutil.copy(src, sub)
done = set()
if os.path.exists(out):
    for l in open(out):
        x = json.loads(l)
        if x.get("diags") is not None: done.add((x["bin"], x["lang"], x["id"]))
def one(j):
    if time.time() - t0 > budget: return None
    b, lang, i = j
    p = subprocess.run(["python3", PROBE, "lsp", "diagnostics", "--settle", "--language-id", lang, "--server-bin", f"{BIN}/tcl-lsp-server-{b}", "--json", f"{sub}/{i}.tcl"], capture_output=True, text=True, timeout=300)
    try:
        d = json.loads(p.stdout)["result"]["diagnostics"]
        r = dict(bin=b, lang=lang, id=i, rc=p.returncode, diags=[[x["line0"], x["col0"], x["severity"], x["code"], x["message"]] for x in d])
    except Exception:
        r = dict(bin=b, lang=lang, id=i, rc=p.returncode, diags=None, err=(p.stdout + p.stderr)[:300])
    open(out, "a").write(json.dumps(r) + "\n")
    return r
jobs = [(b, l, i) for i in ids for l in ("tcl8.6", "tcl9.0") for b in ("base", "fixed") if (b, l, i) not in done]
with ThreadPoolExecutor(1) as ex: res = [r for r in ex.map(one, jobs) if r is not None]
print("ran", len(res), "of", len(jobs), "remaining", len(jobs) - len(res), "bad:", [r["id"] for r in res if r["diags"] is None][:3])
