#!/usr/bin/env python3
"""Run every fx/min repro on fixed/base/pre3072 CLI (tcl8.6, tcl9.1), settled LSP (fixed, tcl8.6, tcl9.1) and tclsh 8.6/9.1.
CLI line:col are 1-based, LSP 0-based.  Writes outputs.txt and outputs.json.  Usage: min.py [file ...]"""
import glob, json, os, re, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
SP = "/tmp/claude-0/s/252694261972/scratchpad"
CLI = [("fixed", "/home/user/rc/target/debug/tcl"), ("base", SP + "/base-3066p1/target/debug/tcl"), ("pre3072", SP + "/tcl-pre3072")]
LSP = "/home/user/rc/target/debug/tcl-lsp-server"
PROBE = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
files = sys.argv[1:] or sorted(glob.glob(HERE + "/m*.test") + glob.glob(HERE + "/m*.tcl"))
def run(c, **k): return subprocess.run(c, capture_output=True, text=True, errors="replace", timeout=300, **k)
def one(f):
    b = os.path.basename(f); d = f"{SP}/v3066/min/{b}"; shutil.rmtree(d, ignore_errors=True); os.makedirs(d); shutil.copy(f, d)
    o = {}
    for n, bin in CLI:
        for dia in ("tcl8.6", "tcl9.1"):
            r = run([bin, "diag", "--json", "--dialect", dia, b], cwd=d)
            j = json.loads(r.stdout[r.stdout.index("["):])[0]["diagnostics"]
            o[f"{n} {dia} (1-based)"] = [f'{x["code"]} {x["line"]}:{x["column"]} {x["message"]}' for x in j]
    for dia in ("tcl8.6", "tcl9.1"):
        r = run(["python3", PROBE, "lsp", "diagnostics", b, "--settle", "--language-id", dia, "--server-bin", LSP, "--json"], cwd=d)
        j = json.loads(r.stdout)["result"]["diagnostics"]
        o[f"lsp {dia} (0-based)"] = [f'{x["code"]} {x["line0"]}:{x["col0"]} {x["message"]}' for x in j]
    for v in ("8.6", "9.1"):
        r = run([os.path.expanduser(f"~/.local/bin/tclsh{v}"), b], cwd=d, stdin=subprocess.DEVNULL)
        t = r.stdout + r.stderr
        o[f"tclsh{v}"] = sorted(set(re.findall(r"can't read \"[^\"]*\"|invalid command name \"[^\"]*\"", t))) + (["FAILED x%d" % t.count("FAILED")] if "FAILED" in t else [])
    return b, o
with ThreadPoolExecutor(6) as ex:
    res = dict(ex.map(one, files))
old = {}
if os.path.exists(HERE + "/outputs.json") and sys.argv[1:]:
    old = json.load(open(HERE + "/outputs.json"))
old.update(res)
json.dump(old, open(HERE + "/outputs.json", "w"), indent=1)
with open(HERE + "/outputs.txt", "w") as fh:
    for b in sorted(old):
        fh.write(f"### {b}\n")
        for k, v in old[b].items():
            fh.write(f"  {k}: {'; '.join(v) if v else '(none)'}\n")
