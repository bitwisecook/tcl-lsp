"""Run the tclsh parity vectors through tclsh, tclvm and the standalone runtime."""
import collections, concurrent.futures as cf, os, pathlib, subprocess, sys
root, runtime = pathlib.Path(sys.argv[1]), sys.argv[2]
vm = root / "target/debug/tclvm"
rel = {"8.4": "8.4.20", "8.5": "8.5.19", "8.6": "8.6.18", "9.0": "9.0.5", "9.1": "9.1.0"}
if len(sys.argv) > 3: rel = {k: v for k, v in rel.items() if k in sys.argv[3].split(",")}
data = root / "rust/tcl-vm/tests/data/tclsh_parity"
def run(cmd, env=None):
    try:
        p = subprocess.run(cmd, capture_output=True, timeout=10, stdin=subprocess.DEVNULL, env={**os.environ, **(env or {})}, cwd="/tmp")
        return p.returncode, p.stdout, p.stderr
    except subprocess.TimeoutExpired:
        return "timeout", b"", b""
def one(job):
    path, r = job
    tree = root / "tmp" / f"tcl{rel[r]}"
    want = run([tree / "unix/tclsh", path], {"TCL_LIBRARY": str(tree / "library")})
    out = []
    for name, cmd in (("vm", [vm, "--tcl-version", r, path]), ("runtime", [runtime, "--quiet", "--tcl-version", r, path])):
        got = run(cmd)
        if got[1] != want[1]:
            a, b = want[1].split(b"\n"), got[1].split(b"\n")
            i = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
            out.append((name, path.stem, r, got[0], a[i:i+1], b[i:i+1], got[2][-160:]))
    return out
jobs = [(p, r) for p in sorted(data.glob("*.tcl")) for r in rel]
bad = collections.defaultdict(list)
with cf.ThreadPoolExecutor(6) as ex:
    for res in ex.map(one, jobs):
        for name, stem, *rest in res:
            bad[name, stem].append(rest)
print(len(jobs), "runs per engine")
for name in ("vm", "runtime"):
    keys = [k for k in bad if k[0] == name]
    print(f"{name}: {len(keys)} vectors differ in {sum(len(bad[k]) for k in keys)} runs")
    for k in keys:
        r = bad[k]
        print(" ", k[1], ",".join(x[0] for x in r), "exit", r[-1][1], "| want", str(r[-1][2])[:110], "| got", str(r[-1][3])[:110], "|", str(r[-1][4])[:120] if r[-1][1] else "")
