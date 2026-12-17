"""Hand-confirmation of minimal repros: CLI new/baseline(c3039519)/pre3072, LSP (new) 8.6+9.1, tclsh 8.6+9.1."""
import json, subprocess, sys, shutil, tempfile
from pathlib import Path
sys.argv = [sys.argv[0]]
H = Path(__file__).resolve().parent
NEW = "/home/user/rc/target/debug/tcl"; SRV = "/home/user/rc/target/debug/tcl-lsp-server"
BASE = "/tmp/claude-0/s/252694261972/scratchpad/base-target/debug/tcl"
OLD = "/tmp/claude-0/s/252694261972/scratchpad/tcl-pre3072"
P = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
def n210(binp, f, d):
    r = subprocess.run([binp, "diag", "--json", "--dialect", d, str(f)], capture_output=True, text=True)
    try: j = json.loads(r.stdout)
    except Exception: return "err"
    ds = j if isinstance(j, list) else j.get("diagnostics", j.get("files", []))
    return r.stdout.count('"W210"')
out = []
for f in sorted((H / "fx/min").glob("*.tcl")):
    row = {"fixture": f.name}
    for lab, b in (("new_ec039233", NEW), ("pre_c3039519", BASE), ("older_d457b2d0", OLD)):
        row[lab] = {d: n210(b, f, d) for d in ("tcl8.6", "tcl9.1")}
    row["lsp_new"] = {}
    for d in ("tcl8.6", "tcl9.1"):
        w = Path(tempfile.mkdtemp()); shutil.copy(f, w / f.name)
        r = subprocess.run(["python3", P, "lsp", "diagnostics", str(w / f.name), "--settle", "--json", "--language-id", d, "--server-bin", SRV, "--server-dir", str(w)], capture_output=True, text=True)
        try: row["lsp_new"][d] = sum(1 for x in json.loads(r.stdout)["result"]["diagnostics"] if x["code"] == "W210")
        except Exception: row["lsp_new"][d] = "err"
    row["tclsh"] = {}
    for v in ("8.6", "9.1"):
        r = subprocess.run([str(Path("~/.local/bin/tclsh" + v).expanduser()), str(f)], capture_output=True, text=True, cwd=f.parent)
        row["tclsh"][v] = {"rc": r.returncode, "err": r.stderr.splitlines()[:1]}
    out.append(row)
(H / "min_results.json").write_text(json.dumps(out, indent=1))
for r in out: print(r["fixture"], "new", r["new_ec039233"], "pre", r["pre_c3039519"]["tcl8.6"], "old", r["older_d457b2d0"]["tcl8.6"], "lsp", r["lsp_new"], "tclsh rc", {k: v["rc"] for k, v in r["tclsh"].items()})
