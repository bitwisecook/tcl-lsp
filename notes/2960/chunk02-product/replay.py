import argparse
import csv
import hashlib
import importlib.util
import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("--audit", type=Path, required=True)
parser.add_argument("--worktree", type=Path, required=True)
parser.add_argument("--output", type=Path, required=True)
parser.add_argument("--issue", type=int, choices=(2658, 2960), required=True)
parser.add_argument("--dialect", action="append")
parser.add_argument("--bin-dir", type=Path)
parser.add_argument("--case", action="append")
parser.add_argument("--workers", type=int, default=2)
args = parser.parse_args()
args.dialect = args.dialect or ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"]
args.worktree = args.worktree.resolve()
args.audit = args.audit.resolve()

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "product_replay", args.audit / "notes/release-2.2.8/tcltest-baseline/product/replay.py"
)
assert spec and spec.loader
driver = importlib.util.module_from_spec(spec)
spec.loader.exec_module(driver)
native = args.audit / "notes" / str(args.issue) / "chunk02-native"
if args.issue == 2960:
    fixtures = [(name, native / f"{name}.tcl") for name in ("a0", "a3")]
else:
    fixtures = [(p.stem, p) for p in (native / "fixtures").glob("*.tcl")]
    fixtures += [(f"computed-trace/{p.stem}", p) for p in (native / "computed-trace").glob("*.tcl")]
if args.case:
    selected = set(args.case)
    fixtures = [(case, path) for case, path in fixtures if case in selected]
    if selected != {case for case, _ in fixtures}:
        raise ValueError(f"Unknown case in {selected}")
bin_dir = args.bin_dir or args.worktree / "target/debug"
tcl = bin_dir / "tcl"
server = bin_dir / "tcl-lsp-server"
binaries = [tcl, server]
heads = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=args.worktree, text=True).strip()
before = [driver.binary_identity(binary) for binary in binaries]
args.output.mkdir(parents=True, exist_ok=True)
rows = []
provenance = {}
fixture_hashes = {}
def observe(fixture):
    name, path = fixture
    return driver.observe_case(args, name, path, tcl, server)

with tempfile.TemporaryDirectory(prefix="chunk02-product-") as directory:
    staged = []
    for case, original in sorted(fixtures):
        fixture = Path(directory) / case / original.name
        fixture.parent.mkdir(parents=True)
        content = original.read_bytes()
        fixture.write_bytes(content)
        fixture_hashes[case] = hashlib.sha256(content).hexdigest()
        staged.append((case, fixture))
    with ThreadPoolExecutor(args.workers) as pool:
        for fixture, (observed, receipts) in zip(staged, pool.map(observe, staged), strict=True):
            for receipt in receipts:
                if receipt["stale"]:
                    raise ValueError(f"Stale binary for {fixture[0]}")
                provenance[receipt["path"]] = receipt
            rows.extend(observed)
            print(f"{fixture[0]}: {len(observed)}/{len(args.dialect)}", flush=True)
if before != [driver.binary_identity(binary) for binary in binaries]:
    raise ValueError("A product binary changed during replay")
if heads != subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=args.worktree, text=True).strip():
    raise ValueError("The worktree changed during replay")
with (args.output / "results.tsv").open("w", newline="") as stream:
    writer = csv.DictWriter(stream, fieldnames=list(rows[0]), delimiter="\t", lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
(args.output / "provenance.json").write_text(json.dumps(
    {"head": heads, "binaries": list(provenance.values()), "fixtures": fixture_hashes}, indent=2
) + "\n")
