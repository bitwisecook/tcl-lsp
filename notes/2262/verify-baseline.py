from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import tempfile

baseline = Path("/tmp/tcl-since-225/rust-5d64999c9/target/debug/tcl")
oracle_dir = Path("/tmp/tcl-batch-validation/ref-bin")
cases = {
    "increment": "proc p {} { set n 1; foreach v [incr n] {}; puts $n }\np\n",
    "unbind": "proc p {} { set x 1; foreach v [unset x] {}; puts [info exists x] }\np\n",
    "pairs": "proc p {} { set n 1; foreach a [incr n] b [incr n] {}; puts $n }\np\n",
    "literal": "proc p {} { set n 1; foreach v {[incr n]} {}; puts $n }\np\n",
    "lmap": "proc p {} { set n 1; lmap v [incr n] {}; puts $n }\np\n",
    "direct-unbind": "proc p {} {\n    set x 1\n    puts [unset x]\n    puts $x\n}\np\n",
    "observed-unbind": "proc p {} {set x 1; puts [unset x]; set rc [catch {set x} m]; puts [list $rc $m]}\np\n",
    "skipped-unbind": "proc p {} {set x 1; puts [catch {error stop; unset x}]; puts $x}\np\n",
}
tasks = [
    (name, source, release)
    for name, source in cases.items()
    for release in ["8.4", "8.5", "8.6", "9.0", "9.1"]
    if name != "lmap" or release >= "8.6"
]

def run(task):
    name, source, release = task
    out = subprocess.run(
        [baseline, "opt", "--source", source, "--profile", "full", "--dialect", f"tcl{release}"],
        check=True, capture_output=True, text=True, timeout=30,
    )
    rewritten = "\n".join(line for line in out.stdout.splitlines() if not line.startswith("#"))
    with tempfile.TemporaryDirectory() as work:
        path = Path(work) / "case.tcl"
        results = []
        for program in [source, rewritten]:
            path.write_text(program)
            observed = subprocess.run(
                [oracle_dir / f"tclsh{release}", path], capture_output=True, text=True, timeout=3,
            )
            results.append([observed.returncode, observed.stdout])
    print(json.dumps(dict(case=name, release=release, source=results[0], opt=results[1])), flush=True)

with ThreadPoolExecutor(max_workers=4) as pool:
    list(pool.map(run, tasks))
