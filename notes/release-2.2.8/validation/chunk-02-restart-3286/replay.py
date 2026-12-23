"""Replay W210 over fixtures/: pinned tclsh, fresh CLI and settled LSP. Usage: replay.py REPO CLI SERVER OUT.json"""
import json, os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

repo, cli, server, out = sys.argv[1:5]
probe = [sys.executable, f"{repo}/.claude/skills/tcl-probe/tcl_probe.py"]
fixtures = sorted((Path(__file__).parent / "fixtures").glob("*.tcl"))
VERSIONS = ["8.4", "8.5", "8.6", "9.0", "9.1"]


def first_release(name):
    return "8.6" if "-try" in name else "8.5" if "-85" in name else "8.4"


def run(*argv):
    done = subprocess.run([*probe, *argv, "--json", "--require-fresh"], capture_output=True, text=True, cwd=repo)
    if done.returncode not in (0, 1):
        raise SystemExit(f"{argv}: {done.stderr or done.stdout}")
    return json.loads(done.stdout)


def w210(node):
    """Every W210 row of a probe result, as 1-based (line, column)."""
    if isinstance(node, dict):
        if node.get("code") == "W210" and ("line1" in node or "line0" in node):
            return {(node.get("line1") or node["line0"] + 1, node.get("col1") or node["col0"] + 1)}
        return set().union(*map(w210, node.values()), set())
    if isinstance(node, list):
        return set().union(*map(w210, node), set())
    return set()


def row(job):
    fixture, version = job
    dialect = f"tcl{version}"
    with tempfile.TemporaryDirectory() as root:
        copy = Path(root, fixture.name)
        copy.write_bytes(fixture.read_bytes())
        native = subprocess.run([os.path.expanduser(f"~/.local/bin/tclsh{version}"), copy], capture_output=True, text=True, cwd=root)
        text = native.stdout + native.stderr
        diag = w210(run("diag", str(copy), "--dialect", dialect, "--tcl-bin", cli))
        lsp = w210(run("lsp", "diagnostics", str(copy), "--settle", "--language-id", dialect, "--server-bin", server))
    unset = [part for part in text.splitlines() if "no such variable" in part or "no such element" in part]
    return dict(fixture=fixture.name, dialect=dialect, tclsh=unset[0].strip() if unset else "no unset read",
                cli=sorted(diag), lsp=sorted(lsp))


with ThreadPoolExecutor(4) as pool:
    rows = list(pool.map(row, [(f, v) for f in fixtures for v in VERSIONS if v >= first_release(f.name)]))
Path(out).write_text(json.dumps(rows, indent=1) + "\n")
bad = 0
for r in rows:
    if r["fixture"].startswith("corpus-"):
        ok = r["cli"] == r["lsp"]
    else:
        ok = r["cli"] == r["lsp"] and bool(r["cli"]) == ("control" in r["fixture"]) == ("no such" in r["tclsh"])
    bad += not ok
    print("ok  " if ok else "BAD ", r["fixture"], r["dialect"], r["tclsh"][:60], r["cli"], "" if r["cli"] == r["lsp"] else r["lsp"])
print(len(rows), "rows,", bad, "bad")
