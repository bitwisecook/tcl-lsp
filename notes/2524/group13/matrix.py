"""matrix.py TCL_BIN — #2524 matrix: tcl diag I230 and tcl opt fold per case, and tclcmp of each rewrite on every pinned release."""
import json, subprocess, sys
from pathlib import Path
tcl = sys.argv[1]
notes = Path("/home/user/tracker/audit/notes/2524/group13")
here = Path(__file__).parent
for src in sorted(notes.glob("case-*.tcl")):
    diag = subprocess.run([tcl, "diag", "--json", "--dialect", "tcl8.6", str(src)], capture_output=True, text=True)
    codes = sorted({d["code"] for f in json.loads(diag.stdout) for d in f.get("diagnostics", [])}) if diag.stdout.strip().startswith("[") else diag.stdout.strip()[:200]
    opt = subprocess.run([tcl, "opt", "--profile", "full", "--dialect", "tcl8.6", str(src)], capture_output=True, text=True)
    rew = here / f"{src.stem}.opt.tcl"; rew.write_text(opt.stdout)
    cmp = subprocess.run([sys.executable, str(here.parent / "tclcmp.py"), str(src), str(rew), "--prelude", str(here / "prelude.tcl")], capture_output=True, text=True)
    print(f"{src.stem}: diag={codes} opt exit {opt.returncode} keeps_other={int('puts other' in opt.stdout)} tclcmp(8.4..9.1, prelude proc db_query) exit {cmp.returncode}")
    for line in cmp.stdout.splitlines():
        if "DIFF" in line:
            print("   " + line)
