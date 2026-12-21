"""Replay the two #3222 renamed-head controls with only O100 enabled."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

def run(argv):
    p = subprocess.run(argv, capture_output=True, text=True, timeout=45)
    return dict(exit=p.returncode, stdout=p.stdout, stderr=p.stderr)

def observe(shell, program, driver):
    return {
        "file": run([shell, program]),
        "source": run([shell, driver, program]),
    }

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--tcl-bin", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    root = Path(__file__).parent.parent / "chunk-04" / "repros"
    rows = []
    with tempfile.TemporaryDirectory(dir=args.output.parent) as temp:
        directory = Path(temp)
        program = directory / "program.tcl"
        driver = directory / "source.tcl"
        driver.write_text("set code [catch {source [lindex $argv 0]} result]\nputs [list $code $result]\nexit $code\n")
        for kind in ("alias-ns-visible", "alias-relative"):
            original = (root / f"{kind}.tcl").read_text()
            rewrites = {}
            for series in ("8.4", "8.5", "8.6", "9.0", "9.1"):
                shell = args.tcl_bin / f"tclsh{series}"
                program.write_text(original)
                before = observe(shell, program, driver)
                if before["file"]["exit"] or before["source"]["exit"]:
                    raise SystemExit(f"Native control failed: {kind} Tcl {series} {before}")
                for dialect in ("tcl", f"tcl{series}"):
                    if dialect not in rewrites:
                        program.write_text(original)
                        opt = run([args.binary, "opt", "--no-colour", "--profile", "off",
                                   "--enable", "O100", "--dialect", dialect, program])
                        if opt["exit"] or opt["stderr"]:
                            raise SystemExit(f"Optimiser failed: {kind} {dialect} {opt}")
                        rewrites[dialect] = opt["stdout"]
                    program.write_text(rewrites[dialect])
                    after = observe(shell, program, driver)
                    rows.append(dict(
                        kind=kind, series=series, dialect=dialect, matches=before == after,
                        original=before, rewrite=after, program=rewrites[dialect],
                    ))
    args.output.write_text(json.dumps(rows, indent=2) + "\n")
    passed = sum(row["matches"] for row in rows)
    print(f"{passed}/{len(rows)} renamed-head comparisons matched")
    return passed != len(rows)

if __name__ == "__main__":
    raise SystemExit(main())
