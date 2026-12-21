"""Replay #2933 C231 against the manifest-pinned Tcl interpreters."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

RELEASES = {
    "8.4": "8.4.20",
    "8.5": "8.5.19",
    "8.6": "8.6.18",
    "9.0": "9.0.5",
    "9.1": "9.1.0",
}

def run(argv, *, stdin=None, cwd=None):
    return subprocess.run(
        argv, input=stdin, cwd=cwd,
        env={**os.environ, "LC_ALL": "C.UTF-8"}, capture_output=True, timeout=30
    )

def outcome(process):
    return {
        "exit": process.returncode,
        "stdout": process.stdout.decode("utf-8", "backslashreplace"),
        "stderr": process.stderr.decode("utf-8", "backslashreplace"),
    }

def execute(shell, path, wrapper):
    return {
        "direct": outcome(run([shell, path])),
        "source": outcome(run([shell, wrapper, path])),
    }

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--tcl-bin", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--profile", default="full")
    parser.add_argument("--enable", action="append", default=[])
    parser.add_argument("--disable", action="append", default=[])
    args = parser.parse_args()
    opt_options = ["--profile", args.profile]
    for code in args.enable:
        opt_options.extend(["--enable", code])
    for code in args.disable:
        opt_options.extend(["--disable", code])
    releases = {}
    for series, patchlevel in RELEASES.items():
        shell = args.tcl_bin / f"tclsh{series}"
        version = run([shell], stdin=b"puts [info patchlevel]\n")
        if version.returncode or version.stdout.strip().decode() != patchlevel:
            raise SystemExit(f"{shell}: expected {patchlevel}, got {outcome(version)}")
        releases[series] = shell

    rows = []
    with tempfile.TemporaryDirectory(dir=args.output.parent) as temp_path:
        directory = Path(temp_path)
        fixture = directory / "program.tcl"
        wrapper = directory / "source-result.tcl"
        wrapper.write_text(
            "set code [catch {source [lindex $argv 0]} result]\n"
            "puts [list SOURCE_RESULT $code $result]\n"
            "exit $code\n"
        )
        for path in sorted(Path(__file__).with_name("repros").glob("*.tcl")):
            fixture.write_bytes(path.read_bytes())
            originals = {series: execute(shell, fixture, wrapper) for series, shell in releases.items()}
            for dialect in ("tcl", *(f"tcl{series}" for series in releases)):
                fixture.write_bytes(path.read_bytes())
                opt = run([args.binary, "opt", *opt_options, "--dialect", dialect, fixture],
                          cwd=directory)
                if opt.returncode:
                    raise SystemExit(f"tcl opt {path.name} {dialect}: {outcome(opt)}")
                fixture.write_bytes(opt.stdout)
                for series, shell in releases.items():
                    expected = originals[series]
                    actual = execute(shell, fixture, wrapper)
                    rows.append({
                        "fixture": path.name, "profile": dialect, "tcl": RELEASES[series],
                        "matching_or_generic": dialect in ("tcl", f"tcl{series}"),
                        "matches": expected == actual, "original": expected, "rewrite": actual,
                    })
                (args.output.parent / f"{args.output.stem}-{path.stem}-{dialect}.tcl").write_bytes(opt.stdout)
    args.output.write_text("".join(json.dumps(row) + "\n" for row in rows))
    target_rows = [row for row in rows if row["matching_or_generic"]]
    print(f"Matching/generic: {sum(row['matches'] for row in target_rows)}/{len(target_rows)}")
    print(f"All: {sum(row['matches'] for row in rows)}/{len(rows)}")
    for row in target_rows:
        if not row["matches"]:
            print(row["fixture"], row["profile"], row["tcl"], row["original"], row["rewrite"])
    return int(any(not row["matches"] for row in target_rows))

if __name__ == "__main__":
    raise SystemExit(main())
