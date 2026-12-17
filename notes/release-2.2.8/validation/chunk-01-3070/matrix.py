#!/usr/bin/env python3
"""Container x operation matrix: is each realm operation applied when nested in catch/if/try/foreach/proc?
Writes fx/min/mx-*.tcl; runs tclsh8.5 truth and `tcl diag --dialect tcl8.5` on fixed+base; prints table."""
import subprocess, re, json
from pathlib import Path
HERE = Path(__file__).resolve().parent
D = HERE/"fx/min"
LIB = "namespace eval lib {proc format args {return U}; namespace export format}\n"
SITE = 'namespace eval n {puts [join [list S [catch {format %b 5} v] $v] |]}\n'
ops = {
  "import":      ("", "namespace eval n {namespace import ::lib::format}"),
  "forget":      ("namespace eval n {namespace import ::lib::format}\n", "namespace eval n {namespace forget ::lib::format}"),
  "delete-src":  ("namespace eval n {namespace import ::lib::format}\n", "namespace delete ::lib"),
  "rename-src":  ("namespace eval n {namespace import ::lib::format}\n", "rename ::lib::format {}"),
  "rename-imp":  ("namespace eval n {namespace import ::lib::format}\n", "rename ::n::format {}"),
}
conts = {
  "bare": "{op}", "catch": "catch {{{op}}}", "if1": "if {{1}} {{{op}}}", "try": "try {{{op}}} on error {{}} {{}}",
  "foreach": "foreach i {{1}} {{{op}}}", "proc": "proc go {{}} {{{op}}}\ngo", "while": "set i 0\nwhile {{$i < 1}} {{{op}; incr i}}",
}
tcl = {"fixed": "/home/user/rc/target/debug/tcl", "base": "/tmp/claude-0/s/252694261972/scratchpad/target-eb43/debug/tcl"}
rows = []
for on, (pre, op) in ops.items():
    for cn, ct in conts.items():
        name = f"mx-{on}-{cn}"
        body = LIB + pre + ct.format(op=op) + "\n" + SITE
        (D/(name+".tcl")).write_text(body)
        out = subprocess.run([str(Path.home()/".local/bin/tclsh8.5"), str(HERE/"truth_runner.tcl"), str(D/(name+".tcl"))], capture_output=True, text=True).stdout
        m = re.search(r"S\|(\d)\|(.*)", out)
        truth = "builtin" if m and m.group(1) == "1" else "user"
        res = {}
        for b, t in tcl.items():
            p = subprocess.run([t, "diag", "--json", "--dialect", "tcl8.5", str(D/(name+".tcl"))], capture_output=True, text=True)
            d = [x for f in json.loads(p.stdout) for x in f["diagnostics"]]
            res[b] = "W138" if any(x["code"] == "W138" for x in d) else "-"
        exp = "W138" if truth == "builtin" else "-"
        rows.append((on, cn, truth, res["fixed"], res["base"], exp))
print("op           container  tclsh8.5   fixed  base   fixed-ok  base-ok")
for on, cn, truth, f, b, e in rows:
    print(f"{on:12} {cn:9} {truth:8}  {f:5}  {b:5}  {'ok' if f==e else 'WRONG':8}  {'ok' if b==e else 'WRONG'}")
json.dump(rows, open(HERE/"results/matrix.json", "w"))
