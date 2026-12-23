"""Replay the iRules cross-event and call-edge fixtures. Usage: replay.py ISSUE REPO CLI SERVER OUT.json"""
import json, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

issue, repo, cli, server, out = sys.argv[1:6]
probe = [sys.executable, f"{repo}/.claude/skills/tcl-probe/tcl_probe.py"]
fixtures = sorted((Path(__file__).parent / "fixtures").glob(f"{issue}-*.tcl"))
WATCHED = {"W210", "IRULE4005"}
# `rust` keeps these two stores for reasons of their own.
KEPT = {"3166-unread-dict.tcl", "3166-unread-elem.tcl"}


def codes(node):
    if isinstance(node, dict):
        own = {node["code"]} & WATCHED if isinstance(node.get("code"), str) else set()
        return own.union(*map(codes, node.values()))
    if isinstance(node, list):
        return set().union(*map(codes, node))
    return set()


def run(*argv):
    done = subprocess.run([*probe, *argv, "--json", "--require-fresh"], capture_output=True, text=True, cwd=repo)
    if done.returncode not in (0, 1):
        raise SystemExit(f"{argv}: {done.stderr or done.stdout}")
    return codes(json.loads(done.stdout))


def row(fixture):
    with tempfile.TemporaryDirectory() as root:
        copy = Path(root, fixture.name)
        copy.write_bytes(fixture.read_bytes())
        diag = run("diag", str(copy), "--dialect", "f5-irules", "--tcl-bin", cli)
        lsp = run("lsp", "diagnostics", str(copy), "--settle", "--language-id", "f5-irules", "--server-bin", server)
        opt = subprocess.run([cli, "opt", "--dialect", "f5-irules", copy], capture_output=True, text=True, check=True).stdout
    rewrites = {code for code in ("O124", "O126") if code in opt}
    name = fixture.name
    want_diag = {"W210"} if "-unset-" in name else set()
    want_opt = {"O126"} if "-unread-" in name and name not in KEPT else {"O124"} if "-uncalled-" in name else set()
    ok = diag == lsp == want_diag and rewrites == want_opt
    return dict(fixture=name, cli=sorted(diag), lsp=sorted(lsp), opt=sorted(rewrites), ok=ok)


with ThreadPoolExecutor(3) as pool:
    rows = list(pool.map(row, fixtures))
Path(out).write_text(json.dumps(rows, indent=1) + "\n")
for r in rows:
    print("ok  " if r["ok"] else "BAD ", r["fixture"], r["cli"], r["lsp"], r["opt"])
print(len(rows), "rows,", sum(not r["ok"] for r in rows), "bad")
