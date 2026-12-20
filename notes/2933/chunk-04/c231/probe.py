"""Run fresh CLI and settled LSP diagnostics over the C231 replay fixtures."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from replay import RELEASES

def probe(argv):
    return json.loads(subprocess.check_output([sys.executable, *map(str, argv)], timeout=90))

def compare(worktree, temp, fixture, series):
    root = temp / f"{fixture.stem}-{series}"
    root.mkdir()
    source = root / fixture.name
    dialect = f"tcl{series}"
    source.write_bytes(f"# tcl-dialect: {dialect}\n".encode() + fixture.read_bytes())
    tool = worktree / ".claude/skills/tcl-probe/tcl_probe.py"
    bin_dir = worktree / "target/debug"
    cli = probe([
        tool, "diag", "--require-fresh", "--show-suppressed", "--json",
        "--tcl-bin", bin_dir / "tcl", "--dialect", dialect, source
    ])
    lsp = probe([
        tool, "lsp", "--require-fresh", "--json", "--settle",
        "--server-bin", bin_dir / "tcl-lsp-server", "diagnostics", source
    ])
    return {"fixture": fixture.name, "dialect": dialect, "cli": cli, "lsp": lsp}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("worktree", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    fixtures = sorted(Path(__file__).with_name("repros").glob("*.tcl"))
    with tempfile.TemporaryDirectory(dir=args.output.parent) as directory, ThreadPoolExecutor(max_workers=4) as pool:
        futures = [
            pool.submit(compare, args.worktree, Path(directory), fixture, series)
            for fixture in fixtures for series in RELEASES
        ]
        rows = [future.result() for future in futures]
    args.output.write_text("".join(json.dumps(row) + "\n" for row in rows))
    print(f"{len(rows)} fresh CLI and settled LSP pairs written to {args.output}")

if __name__ == "__main__":
    main()
