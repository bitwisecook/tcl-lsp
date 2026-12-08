"""Compare original vs `tcl opt` output under pinned tclsh releases.

usage: python3 rewrite_compare.py TCL_BIN SCRIPT_DIR OUT_JSONL
"""
import json, os, subprocess, sys, tempfile
from pathlib import Path

RELEASES = ["8.4", "8.5", "8.6", "9.0", "9.1"]
TCLSH = Path.home() / ".local/bin"


def run(tclsh, path):
    p = subprocess.run([str(TCLSH / f"tclsh{tclsh}"), path.name], capture_output=True, text=True, timeout=60, cwd=path.parent)
    return {"stdout": p.stdout, "stderr": p.stderr, "exit": p.returncode}


def main():
    tcl, scripts, out = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
    rows, bad = [], 0
    with tempfile.TemporaryDirectory() as tmp:
        for script in sorted(scripts.resolve().glob("*.tcl")):
            opt = subprocess.run([tcl, "opt", "--dialect", "tcl8.6", str(script)], capture_output=True, text=True)
            optimised = Path(tmp) / script.name
            optimised.write_text(opt.stdout)
            rewritten = opt.stdout != script.read_text()
            for rel in RELEASES:
                a, b = run(rel, script), run(rel, optimised)
                same = a == b
                bad += not same
                rows.append({"script": script.name, "tclsh": rel, "rewritten": rewritten,
                             "opt_exit": opt.returncode, "same": same, "original": a, "optimised": b})
    out.write_text("".join(json.dumps(r) + "\n" for r in rows))
    print(f"{len(rows)} comparisons, {sum(r['rewritten'] for r in rows) // len(RELEASES)} scripts rewritten, {bad} mismatches")
    for r in rows:
        if not r["same"]:
            print("MISMATCH", r["script"], r["tclsh"], r["original"], r["optimised"])
    return 1 if bad else 0


sys.exit(main())
