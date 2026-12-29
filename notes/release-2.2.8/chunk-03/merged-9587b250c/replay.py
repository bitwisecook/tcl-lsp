"""Compare original and rewritten programs on the pinned Tcl releases.
usage: replay.py <binary> <repro-dir> <output.jsonl> [opt args...]"""
import concurrent.futures as cf, json, os, pathlib, subprocess, sys, tempfile
binary, repros, output, extra = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3], sys.argv[4:]
PINS = {"8.4": "8.4.20", "8.5": "8.5.19", "8.6": "8.6.18", "9.0": "9.0.5", "9.1": "9.1.0"}
ENV = {**os.environ, "LC_ALL": "C.UTF-8"}
def run(argv, **kw):
    try:
        p = subprocess.run(argv, capture_output=True, timeout=20, env=ENV, **kw)
        return [p.returncode, p.stdout.decode("utf-8", "backslashreplace"), p.stderr.decode("utf-8", "backslashreplace")]
    except subprocess.TimeoutExpired:
        return ["timeout", "", ""]
for series, patch in PINS.items():
    assert run([f"tclsh{series}"], input=b"puts [info patchlevel]\n")[1].strip() == patch
WRAP = "set code [catch {source [lindex $argv 0]} result]\nputs [list SOURCE_RESULT $code $result]\nexit $code\n"
def execute(series, text, tmp):
    f, w = tmp / "program.tcl", tmp / "wrap.tcl"
    f.write_text(text); w.write_text(WRAP)
    return {"direct": run([f"tclsh{series}", "program.tcl"], cwd=tmp), "source": run([f"tclsh{series}", "wrap.tcl", "program.tcl"], cwd=tmp)}
def one(job):
    path, series = job
    rows = []
    with tempfile.TemporaryDirectory() as t:
        tmp = pathlib.Path(t); text = path.read_text()
        original = execute(series, text, tmp)
        for dialect in ("tcl", f"tcl{series}"):
            src = tmp / "in.tcl"; src.write_text(text)
            opt = run([binary, "opt", "--profile", "full", *extra, "--dialect", dialect, "in.tcl"], cwd=tmp)
            assert opt[0] == 0, (path, opt)
            rewrite = execute(series, opt[1], tmp)
            rows.append({"fixture": path.name, "profile": dialect, "tcl": PINS[series], "matches": original == rewrite, "original": original, "rewrite": rewrite, "text": opt[1]})
    return rows
jobs = [(p, s) for p in sorted(repros.glob("*.tcl")) for s in PINS]
with cf.ThreadPoolExecutor(4) as ex:
    rows = [r for rs in ex.map(one, jobs) for r in rs]
pathlib.Path(output).write_text("".join(json.dumps(r) + "\n" for r in rows))
print(f"{sum(r['matches'] for r in rows)}/{len(rows)}")
for name in sorted({r["fixture"] for r in rows if not r["matches"]}):
    bad = [r for r in rows if r["fixture"] == name and not r["matches"]]
    print(name, len(bad), sorted({r["tcl"] for r in bad}), repr(bad[0]["original"]["direct"][1][:60]), repr(bad[0]["rewrite"]["direct"][1][:60]))
