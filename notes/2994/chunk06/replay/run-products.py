"""Replay C240 on freshly built tcl and settled tcl-lsp-server."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("worktree", type=Path)
parser.add_argument("tcl_bins", type=Path)
parser.add_argument("receipt", type=Path)
args = parser.parse_args()
root = Path(__file__).parent
repo = args.worktree.resolve()
probe = repo / ".claude/skills/tcl-probe/tcl_probe.py"
targets = repo / "target/debug"
profiles = ("tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1")
cases = {
    "original/path-only-tcloo-receiver.tcl": ([], [7]),
    "path-guards/path-guards.tcl": ([10, 11, 13], [8, 10, 11, 13]),
    "lifetime-check/lifetime-check.tcl": ([5, 9], [5, 7, 9, 12]),
    "class-lifetime/class-lifetime.tcl": ([14, 15], [14, 15, 16]),
    "class-retirements/class-retirements.tcl": ([11, 12], [11, 12]),
    "moved-shadow/moved-shadow.tcl": ([], [9]),
    "namespace-lifetime/namespace-lifetime.tcl": ([9, 13], [6, 9, 13, 15]),
    "aliased-teardown/aliased-teardown.tcl": ([7], [4, 7]),
    "moved-class-teardown/moved-class-teardown.tcl": ([8], [6, 8]),
    "reused-class/reused-class.tcl": ([7], [7]),
}
env = dict(os.environ, TCL_PROBE_TCLSH_DIR=str(args.tcl_bins.resolve()))

def run(*words):
    proc = subprocess.run(
        [sys.executable, str(probe), *map(str, words), "--require-fresh", "--json"],
        cwd=repo, env=env, text=True, capture_output=True, timeout=180,
    )
    if proc.returncode:
        raise RuntimeError(f"{words}: {proc.stderr}\n{proc.stdout}")
    return json.loads(proc.stdout)

def check_cli():
    flags = [word for profile in profiles for word in ("--dialect", profile)]
    result = run("diag", *(root / fixture for fixture in cases), *flags,
                 "--tcl-bin", targets / "tcl", "--show-suppressed", "--oracle")
    for fixture, (supported, unsupported) in cases.items():
        for dialect in profiles:
            rows = [
                d for d in result["diagnostics"]
                if d["file"] == str(root / fixture) and d["dialect"] == dialect
            ]
            actual = sorted(r["line1"] for r in rows if r["code"] == "W123" and not r["suppressed"])
            if dialect in profiles[:2]:
                assert any(r["code"] == "W002" and "oo::class" in r["message"] for r in rows), (fixture, dialect, rows)
            expected = unsupported if dialect == "tcl8.4" else supported
            assert actual == expected, (fixture, dialect, actual, expected)
    return result

def check_lsp(job):
    fixture, dialect, op, line, col = job
    source_path = root / fixture
    with tempfile.TemporaryDirectory(dir=root) as workspace:
        path = Path(workspace) / source_path.name
        path.write_text(f"# tcl-dialect: {dialect}\n" + source_path.read_text())
        extra = ["--settle"] if op == "diagnostics" else [str(line), str(col)]
        product = run("lsp", op, path, *extra, "--server-bin", targets / "tcl-lsp-server", "--scan-timeout", "65")
    result = product["result"]
    if op == "diagnostics":
        assert result["publish"] == "settled", result
        actual = sorted(d["line1"] - 1 for d in result["diagnostics"] if d["code"] == "W123")
        expected = cases[fixture][0]
        assert actual == expected, (fixture, dialect, actual, expected)
    elif op == "hover":
        assert "::K::alpha" in result["contents"], result
    else:
        assert any(item["label"] == "alpha" for item in result["items"]), result
    key = f"{fixture}:{dialect}:{op}:{line}:{col}"
    return key, product

original = next(iter(cases))
jobs = [
    (fixture, dialect, "diagnostics", None, None)
    for fixture in cases for dialect in profiles[2:]
]
jobs.extend(
    (original, dialect, op, line, col)
    for dialect in profiles[2:]
    for op in ("hover", "completion")
    for line, col in ((7, 9), (8, 17))
)
with ThreadPoolExecutor(max_workers=5) as pool:
    cli = pool.submit(check_cli)
    lsp = dict(pool.map(check_lsp, jobs))
    evidence = {"cli": cli.result(), "lsp": lsp}
args.receipt.write_text(json.dumps(evidence, indent=2) + "\n")
print(f"{len(cases) * len(profiles)} CLI profiles and {len(lsp)} LSP checks passed")
