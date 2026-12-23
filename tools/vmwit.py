"""Run issue examples under tclvm and compare stdout/exit/error line with tclsh. usage: vmwit.py NAME TCLVM"""
import concurrent.futures as cf, json, os, re, subprocess, sys, tempfile, collections
name, vm = sys.argv[1:3]
T = "/home/user/tcl-lsp/tmp"
SH = {"8.6": f"{T}/tcl8.6.18", "9.0": f"{T}/tcl9.0.5"}
own = {int(a) for a, u in (l.split("\t") for l in open("/home/user/ledger/authors.tsv")) if u.strip() == "bitwisecook"}
issues = [json.loads(l) for l in open("/home/user/ledger/issues.jsonl")]
lab = lambda x: {l if isinstance(l, str) else l["name"] for l in x["labels"]}
issues = [x for x in issues if x["number"] in own and (lab(x) & {"tclvm","runtime","wasm-runtime"} or "VM" in x["title"]) and (x["state"] == "open" or (x["closed_at"] or "") >= "2026-12-02T19:22")]
def run(cmd, cwd, env):
    try:
        p = subprocess.run(["unshare", "-rn"] + cmd, cwd=cwd, env=env, capture_output=True, timeout=6, stdin=subprocess.DEVNULL)
        return [p.returncode, p.stdout.decode("utf8", "replace"), re.sub(r"/tmp/\S+", "", p.stderr.decode("utf8", "replace").split("\n")[0])]
    except subprocess.TimeoutExpired: return ["timeout", "", ""]
def one(job):
    n, i, code = job; r = {"issue": n, "block": i, "v": {}}
    for v, d in SH.items():
        out = []
        for who in ("sh", "vm"):
            with tempfile.TemporaryDirectory() as t:
                open(f"{t}/w.tcl", "w").write(code)
                env = {"PATH": "/usr/bin:/bin", "HOME": t} | ({"TCL_LIBRARY": f"{d}/library"} if who == "sh" else {})
                out.append(run([f"{d}/unix/tclsh", "w.tcl"] if who == "sh" else [vm, "--tcl-version", v, "w.tcl"], t, env))
        r["v"][v] = out
    return r
jobs = [(x["number"], i, m.group(1)) for x in issues for i, m in enumerate(re.finditer(r"```tcl\r?\n(.*?)```", x["body"] or "", re.S)) if not re.search(r"^\s*when\s+[A-Z_]+", m.group(1), re.M)]
with cf.ThreadPoolExecutor(4) as ex: res = list(ex.map(one, jobs))
json.dump(res, open(f"/home/user/ledger/vm-{name}.json", "w"), indent=1)
bad = collections.defaultdict(set)
for r in res:
    for v, (a, b) in r["v"].items():
        if a != b: bad[(r["issue"], r["block"])].add(v)
print(len(res), "examples;", len(bad), "differ;", len({k[0] for k in bad}), "issues")
for k, v in sorted(bad.items()):
    r = next(r for r in res if (r["issue"], r["block"]) == k); a, b = r["v"][min(v)]
    print(k, sorted(v), "\n   tclsh", str(a)[:170], "\n   vm   ", str(b)[:170])
