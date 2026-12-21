"""Verify O100 against Tcl reference outcomes for signed edges and controls."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

CASES = {
    "max_plus_one": ("9223372036854775807", "1"),
    "min_minus_one": ("-9223372036854775808", "-1"),
    "max_minus_one": ("9223372036854775807", "-1"),
    "min_plus_one": ("-9223372036854775808", "1"),
    "ordinary": ("40", "2"),
}

def run(argv, *, cwd=None, stdin=None):
    process = subprocess.run(
        argv, input=stdin, capture_output=True, text=True, cwd=cwd,
        env={**os.environ, "LC_ALL": "C.UTF-8"}, timeout=30,
    )
    return dict(exit=process.returncode, stdout=process.stdout, stderr=process.stderr)

def observe(shell, fixture, driver):
    return {
        "file": run([shell, fixture]),
        "source": run([shell, driver, fixture]),
    }

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkout", required=True, type=Path)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--tcl-bin", required=True, type=Path)
    parser.add_argument("--native", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    reference = json.loads(args.native.read_text())
    if len(reference) != 50:
        raise SystemExit(f"Expected 50 paired native controls, found {len(reference)}")
    patchlevels = {row["tcl"] for row in reference}
    shells = {patchlevel: args.tcl_bin / f'tclsh{patchlevel.rsplit(".", 1)[0]}'
              for patchlevel in patchlevels}
    for patchlevel, shell in sorted(shells.items()):
        expected = dict(exit=0, stdout=f"{patchlevel}\n", stderr="")
        actual = run([shell], stdin="puts [info patchlevel]\n")
        if actual != expected:
            raise SystemExit(f"{shell}: expected {expected}, got {actual}")

    sha = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=args.checkout, text=True,
    ).strip()
    with args.binary.open("rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    checks = []
    with tempfile.TemporaryDirectory(dir=args.output.parent) as tmp:
        directory = Path(tmp)
        fixture = directory / "case.tcl"
        driver = directory / "source-result.tcl"
        driver.write_text(
            "set code [catch {source [lindex $argv 0]} result]\n"
            "puts [list SOURCE_RESULT $code $result]\n"
            "exit $code\n"
        )
        fixture.write_text("set a 1\n")
        probe = args.checkout / ".claude/skills/tcl-probe/tcl_probe.py"
        fresh = run([
            sys.executable, probe, "diag", fixture, "--tcl-bin", args.binary,
            "--dialect", "tcl9.0", "--require-fresh", "--json",
        ], cwd=args.checkout)
        if fresh["exit"] != 0:
            raise SystemExit(f"Freshness probe failed: {fresh}")
        programs = {}
        for case, (initial, amount) in CASES.items():
            for index, slot in enumerate(("n", "a(n)")):
                for form in ("variable", "literal"):
                    operand = "$d" if form == "variable" else amount
                    key = (case, slot, form)
                    label = f"{case}_{index}_{form}"
                    start = f"# BEGIN O100 {label}\n"
                    end = f"# END O100 {label}\n"
                    tcl = (
                        f'proc p {{}} {{\n    set {slot} {initial}\n    set d {amount}\n'
                        f'    puts "value=[incr {slot} {operand}]"\n}}\np\n'
                    )
                    path = directory / f"{label}.tcl"
                    path.write_text(start + tcl + end)
                    programs[key] = (path, start, end, tcl)

        dialects = ["tcl", *(f'tcl{level.rsplit(".", 1)[0]}' for level in sorted(patchlevels))]
        rewrites = {}
        for dialect in dialects:
            # The CLI optimises each input separately before joining the output.
            opt = run([
                args.binary, "opt", "--no-colour", "--profile", "full", "--dialect", dialect,
                *(path for path, _, _, _ in programs.values()),
            ], cwd=directory)
            if opt["exit"] != 0 or opt["stderr"]:
                raise SystemExit(f"Optimiser failed for {dialect}: {opt}")
            for key, (_, start, end, _) in programs.items():
                before, found_start, after = opt["stdout"].partition(start)
                rewrite, found_end, remainder = after.partition(end)
                if not (found_start and found_end) or start in remainder or end in before:
                    raise SystemExit(f"Missing or duplicate optimiser output boundary: {dialect} {key}")
                rewrites[(*key, dialect)] = rewrite

        for row in reference:
            patchlevel, case, slot = row["tcl"], row["case"], row["slot"]
            shell = shells[patchlevel]
            series = patchlevel.rsplit(".", 1)[0]
            for form in ("variable", "literal"):
                key = (case, slot, form)
                expected = row[form]
                fixture.write_text(programs[key][3])
                if observe(shell, fixture, driver) != expected:
                    raise SystemExit(f"Native control drift: {patchlevel} {case} {slot} {form}")
                for dialect in ("tcl", f"tcl{series}"):
                    rewrite = rewrites[(*key, dialect)]
                    fixture.write_text(rewrite)
                    actual = observe(shell, fixture, driver)
                    checks.append(dict(
                        patchlevel=patchlevel, case=case, slot=slot, form=form,
                        dialect=dialect, matches=actual == expected,
                        expected=expected, actual=actual, rewrite=rewrite,
                    ))
    failed = [check for check in checks if not check["matches"]]
    args.output.write_text(json.dumps(dict(
        sha=sha, sha256=digest, fresh=fresh, checks=checks,
    ), indent=2) + "\n")
    print(f"{sha} {len(checks) - len(failed)}/{len(checks)} comparisons passed")
    for check in failed:
        print(*(check[key] for key in ("patchlevel", "case", "slot", "form", "dialect")))
    return bool(failed)

if __name__ == "__main__":
    raise SystemExit(main())
