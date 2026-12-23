"""Run every issue's Tcl examples through the work and rust CLIs and compare."""
import collections, concurrent.futures as cf, json, os, re, subprocess, sys, tempfile
B = {n: p for n, d in (("work", "work"), ("rust", "tcl-lsp")) if os.path.exists(p := f"/home/user/{d}/target/debug/tcl")}
T = "/home/user/tcl-lsp/tmp"
SH = {"8.6": f"{T}/tcl8.6.18", "9.0": f"{T}/tcl9.0.5"}
own = {int(a) for a, u in (l.split("\t") for l in open("/home/user/ledger/authors.tsv")) if u.strip() == "bitwisecook"}
issues = [json.loads(l) for l in open("/home/user/ledger/issues.jsonl")]
issues = [x for x in issues if x["state"] == "open" or (x["closed_at"] or "") >= "2026-12-02T19:22"]

def run(cmd, cwd, env=None, t=20):
    try:
        p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, timeout=t, stdin=subprocess.DEVNULL)
        return p.returncode, p.stdout.decode("utf8", "replace"), p.stderr.decode("utf8", "replace")
    except subprocess.TimeoutExpired:
        return "timeout", "", ""

def tclsh(v, path, cwd):
    env = {"PATH": "/usr/bin:/bin", "TCL_LIBRARY": f"{SH[v]}/library", "HOME": cwd}
    rc, o, e = run(["unshare", "-rn", f"{SH[v]}/unix/tclsh", path], cwd, env, 8)
    return rc, o, re.sub(r"(line \d+|file \"[^\"]*\"|/tmp/\S+)", "", e.split("\n")[0])

def diags(bin_, dialect, path, cwd):
    rc, o, e = run([bin_, "diag", "--json", "--dialect", dialect, path], cwd)
    try: j = json.loads(o[o.index("["):])
    except ValueError: return [f"ERR {rc} {e[:80]}"]
    out = []
    def walk(n):
        if isinstance(n, dict):
            if "code" in n and ("range" in n or "line" in n or "start" in n):
                r = n.get("range") or n
                s = r.get("start", r) if isinstance(r, dict) else {}
                line = s.get("line") if isinstance(s, dict) else n.get("line")
                out.append(f"{n['code']}@{line}")
            else: [walk(v) for v in n.values()]
        elif isinstance(n, list): [walk(v) for v in n]
    walk(j)
    return sorted(out)

def one(job):
    num, i, code = job
    r = {"issue": num, "block": i}
    irule = bool(re.search(r"^\s*when\s+[A-Z_]+", code, re.M))
    dialect = "f5-irules" if irule else "tcl8.6"
    with tempfile.TemporaryDirectory() as d:
        src = f"{d}/w.tcl"; open(src, "w").write(code)
        base = {} if irule or num not in own else {v: tclsh(v, "w.tcl", d) for v in SH}
        for n, b in B.items():
            r[n] = {"diag": diags(b, dialect, "w.tcl", d), "bad": []}
            for tier in ([], ["--profile", "full"]):
                rc, o, e = run([b, "opt", "--dialect", dialect, *tier, "w.tcl"], d)
                k = "full" if tier else "std"
                r[n][k] = o if rc == 0 else f"ERR {rc} {e[:120]}"
                if rc != 0 or not base: continue
                os.makedirs(f"{d}/{n}{k}", exist_ok=True)
                open(f"{d}/{n}{k}/w.tcl", "w").write(o)
                for v in (["8.6"] if o != code else []):
                    got = tclsh(v, "w.tcl", f"{d}/{n}{k}")
                    if got != base[v]: r[n]["bad"].append([k, v, base[v], got])
    return r

jobs = [(x["number"], i, m.group(1)) for x in issues for i, m in enumerate(re.finditer(r"```tcl\r?\n(.*?)```", x["body"] or "", re.S))]
if len(sys.argv) > 1: jobs = [j for j in jobs if j[0] in map(int, sys.argv[1:])]
with cf.ThreadPoolExecutor(4) as ex: res = list(ex.map(one, jobs))
json.dump(res, open("/home/user/ledger/witness.json" if len(sys.argv) == 1 else "/tmp/w1.json", "w"), indent=1)
print(len(res), "examples")
for n in B: print(n, "wrong after opt:", sum(bool(r[n]["bad"]) for r in res), "cli errors:", sum(str(r[n]["std"]).startswith("ERR") for r in res))
if len(B) == 2: print("diag differs:", sum(r["work"]["diag"] != r["rust"]["diag"] for r in res))
