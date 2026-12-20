#!/usr/bin/env python3
"""Compare tcl opt output with the input using the same script path for both."""

import argparse
from pathlib import Path
import re
import subprocess
import tempfile

RELEASES = {"8.4": "8.4.20", "8.5": "8.5.19", "8.6": "8.6.18", "9.0": "9.0.5", "9.1": "9.1.0"}
PROFILES = ("off", "readability", "standard", "full", "aggressive")


def outcome(process):
    # Rewrites can shift line numbers in otherwise identical Tcl error traces.
    stderr = re.sub(rb" line [0-9]+\)", b" line N)", process.stderr)
    return process.returncode, process.stdout, stderr


def compare(shell, binary, fixture, series, profile, directory, rewritten=None):
    source = directory / "main.tcl"
    source.write_bytes(fixture.read_bytes())
    library = fixture.with_name("lib.tcl")
    if library.exists():
        (directory / "lib.tcl").write_bytes(library.read_bytes())
    (directory / "result.tcl").write_text(
        'puts stderr [list [catch {source main.tcl} result] $result]\n'
    )

    def run():
        return tuple(
            outcome(subprocess.run([shell, name], cwd=directory, capture_output=True))
            for name in ("main.tcl", "result.tcl")
        )

    original = run()
    if rewritten is None:
        rewritten = subprocess.run(
            [binary, "opt", "--dialect", f"tcl{series}", "--profile", profile, "main.tcl"],
            cwd=directory,
            capture_output=True,
            check=True,
        ).stdout
    source.write_bytes(rewritten)
    optimised = run()
    return original, optimised


def batch_rewrites(binary, fixtures, series, profile):
    # The CLI analyses each input independently and concatenates the rewrites.
    # Place a Tcl comment before each input so we can split that output again.
    marker = b"# c351-replay-fixture\n"
    with tempfile.TemporaryDirectory() as work:
        directory = Path(work)
        inputs = []
        for index, fixture in enumerate(fixtures):
            path = directory / f"fixture-{index:04d}.tcl"
            path.write_bytes(marker + fixture.read_bytes())
            inputs.append(path)
        output = directory / "rewrites.tcl"
        subprocess.run(
            [binary, "opt", "--dialect", f"tcl{series}", "--profile", profile,
             "-o", output, *inputs],
            cwd=directory,
            capture_output=True,
            check=True,
        )
        prelude, *rewrites = output.read_bytes().split(marker)
    if prelude.strip() or len(rewrites) != len(fixtures):
        raise ValueError("rewrites do not contain exactly one marker per fixture")
    return rewrites


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("tcl_bin_dir", type=Path)
    parser.add_argument("fixture", type=Path, nargs="+")
    parser.add_argument("--batch", action="store_true", help="use one opt call per profile and dialect")
    args = parser.parse_args()
    binary = args.binary.resolve()
    matches = failures = 0
    for series, patchlevel in RELEASES.items():
        shell = (args.tcl_bin_dir / f"tclsh{series}").resolve()
        actual = subprocess.run(
            [shell], input="puts [info patchlevel]\n", text=True, capture_output=True, check=True
        ).stdout.strip()
        if actual != patchlevel:
            raise SystemExit(f"{shell}: expected {patchlevel}, found {actual}")
        for profile in PROFILES:
            rewrites = (
                batch_rewrites(binary, args.fixture, series, profile)
                if args.batch
                else [None] * len(args.fixture)
            )
            for fixture, rewritten in zip(args.fixture, rewrites, strict=True):
                with tempfile.TemporaryDirectory() as work:
                    original, rewrite = compare(
                        shell, binary, fixture, series, profile, Path(work), rewritten
                    )
                if original == rewrite:
                    matches += 1
                else:
                    failures += 1
                    print(f"MISMATCH {fixture} tcl{patchlevel} {profile}\n{original!r}\n{rewrite!r}")
    print(f"{matches} matched, {failures} mismatched")
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
