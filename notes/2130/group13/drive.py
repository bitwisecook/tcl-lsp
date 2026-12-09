"""drive.py TCL_BIN PACK — `tcl spec export --json` on PACK; print each notice's line and reason."""
import json, subprocess, sys
tcl, pack = sys.argv[1], sys.argv[2]
run = subprocess.run([tcl, "spec", "export", pack, "--json"], capture_output=True, text=True)
print(f"$ tcl spec export {pack.rsplit('/', 1)[-1]} --json  -> exit {run.returncode}")
data = json.loads(run.stdout)
for notice in data.get("notices", []):
    print(f"  line {notice.get('line')}: {notice.get('reason')}")
print(f"  ({len(data.get('notices', []))} notices)")
