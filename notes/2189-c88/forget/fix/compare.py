"""Run a Tcl fixture under pinned tclsh, tclvm and the standalone runtime; compare streams and status."""
import argparse, hashlib, os, subprocess, sys
from pathlib import Path

RELEASES = ["8.4", "8.5", "8.6", "9.0", "9.1"]


def run(cmd, cwd):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=120)
    return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("fixture")
    ap.add_argument("--target", required=True)
    ap.add_argument("--releases", default=",".join(RELEASES))
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    fixture = Path(a.fixture).resolve()
    out = Path(a.out); out.mkdir(parents=True, exist_ok=True)
    tclvm = Path(a.target) / "debug/tclvm"
    standalone = Path(a.target) / "debug/examples/run_script"
    lines, mismatches = [], 0
    for rel in a.releases.split(","):
        tclsh = f"tclsh{rel}"
        engines = {
            "ref": [tclsh, fixture.name],
            "native": [str(tclvm), "--tcl-version", rel, fixture.name],
            "standalone": [str(standalone), "--quiet", "--tcl-version", rel, fixture.name],
        }
        results = {}
        for name, cmd in engines.items():
            try:
                results[name] = run(cmd, fixture.parent)
            except FileNotFoundError as e:
                results[name] = (None, "", f"UNVERIFIED: {e}")
            code, so, se = results[name]
            stem = out / f"{fixture.stem}-{rel.replace('.', '_')}-{name}"
            stem.with_suffix(".stdout").write_text(so)
            stem.with_suffix(".stderr").write_text(se)
            stem.with_suffix(".status").write_text(f"{code}\n")
        ref = results["ref"]
        for name in ("native", "standalone"):
            same = results[name] == ref
            mismatches += not same
            parts = [f"{k}={'same' if results[name][i] == ref[i] else 'DIFF'}" for i, k in enumerate(("status", "stdout", "stderr"))]
            lines.append(f"{fixture.stem} {rel} {name}: {'MATCH' if same else 'MISMATCH'} ({' '.join(parts)})")
    for p in (tclvm, standalone):
        if p.exists():
            lines.append(f"sha256 {hashlib.sha256(p.read_bytes()).hexdigest()} {p}")
    lines.append(f"sha256 {hashlib.sha256(fixture.read_bytes()).hexdigest()} {fixture.name}")
    report = "\n".join(lines) + "\n"
    (out / f"{fixture.stem}-summary.txt").write_text(report)
    print(report, end="")
    sys.exit(1 if mismatches else 0)


if __name__ == "__main__":
    main()
