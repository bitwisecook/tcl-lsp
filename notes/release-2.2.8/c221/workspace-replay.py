"""Replay C221's workspace controls from a clean product build."""

from argparse import ArgumentParser
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


VERSIONS = ("8.4", "8.5", "8.6", "9.0", "9.1")
ORDINARY = "proc peek {} {upvar 1 s v; puts $v}\n"
STORES = "proc p {} {set s 1; set s 2; peek}\n"
SETUP = """
proc setup {} {
    rename ::set ::original_set
    proc ::set {name value} {puts $value; uplevel 1 [list ::original_set $name $value]}
}
"""
OBSERVE = (
    'proc observe {command op} {if {[lindex $command 1] eq "s"} {puts [lindex $command 2]}}\n'
    "trace add execution set enter observe\n"
)
INCOMING = {
    "incoming-direct": "source {target}\n",
    "incoming-substitution": "list [source {target}]\n",
    "incoming-procedure": "proc run {{}} {{source {target}}}\nrun\n",
    "incoming-alias": "interp alias {{}} enter {{}} source\nenter {target}\n",
    "incoming-eval": "set script {{source {target}}}\neval $script\n",
}


def fixtures(root):
    rebound = Path(__file__).with_name("repros") / "rebound" / "lib.tcl"
    cases = {
        "absolute-ordinary": (ORDINARY, True, STORES + "p\n", 1, b"2\n"),
        "absolute-rebound": (rebound.read_text(), True, STORES + "p\n", 0, b"1\n2\n2\n"),
        "absolute-delayed": (ORDINARY + SETUP, True, STORES + "setup\np\n", 0, b"1\n2\n2\n"),
        "relative-ordinary": (ORDINARY, False, STORES + "p\n", 0, b"1\n2\n2\n"),
    }
    for case, (contents, absolute, caller, _, _) in cases.items():
        directory = root / case
        directory.mkdir()
        library = directory / "lib.tcl"
        library.write_text(contents)
        word = "{" + str(library) + "}" if absolute else "lib.tcl"
        (directory / "main.tcl").write_text(f"source {word}\n" + caller)
    for case, driver in INCOMING.items():
        directory = root / case
        directory.mkdir()
        library = directory / "lib.tcl"
        script = directory / "main.tcl"
        library.write_text(ORDINARY)
        script.write_text(f"source {{{library}}}\n" + STORES + "p\n")
        (directory / "driver.tcl").write_text(
            OBSERVE + driver.format(target="{" + str(script) + "}")
        )
    return cases


def verify_native(root, cases, tcl_bin_dir):
    for version in VERSIONS:
        scripts = [(case, root / case / "main.tcl", row[4]) for case, row in cases.items()]
        scripts.extend(
            (case, root / case / "driver.tcl", b"1\n2\n2\n") for case in INCOMING
        )
        for name, script, expected_stdout in scripts:
            result = subprocess.run(
                [tcl_bin_dir / f"tclsh{version}", script],
                cwd=root / "absolute-rebound",
                capture_output=True,
                check=True,
                timeout=20,
            )
            assert (result.stdout, result.stderr) == (expected_stdout, b""), (name, result)
            print(version, name, "native", expected_stdout.decode().strip().replace("\n", ","), sep="\t")


def count_w220(value):
    if isinstance(value, dict):
        return int(value.get("code") == "W220") + sum(map(count_w220, value.values()))
    if isinstance(value, list):
        return sum(map(count_w220, value))
    return 0


def verify_products(root, cases, repo, cli, server, outdir):
    probe = repo / ".claude/skills/tcl-probe/tcl_probe.py"

    def replay(row):
        version, case, product = row
        dialect = f"tcl{version}"
        script = root / case / "main.tcl"
        if product == "CLI":
            inputs = [script]
            if case in INCOMING:
                inputs.append(script.with_name("driver.tcl"))
            args = ["diag", *inputs, "--tcl-bin", cli, "--dialect", dialect, "--show-suppressed"]
        else:
            args = ["lsp", "diagnostics", script, "--server-bin", server, "--language-id", dialect, "--settle"]
        result = subprocess.run(
            [sys.executable, probe, *args, "--require-fresh", "--json"],
            cwd=repo,
            capture_output=True,
            check=True,
            timeout=120,
        )
        if outdir:
            (outdir / f"{dialect}-{case}-{product}.json").write_bytes(result.stdout)
        payload = json.loads(result.stdout)
        if product == "CLI":
            count = sum(
                diag["code"] == "W220" and Path(diag["file"]).name == "main.tcl"
                for diag in payload["diagnostics"]
            )
        else:
            count = count_w220(payload)
        expected = 0 if case in INCOMING else cases[case][3]
        print(version, case, product, count, sep="\t", flush=True)
        return (row, count, expected) if count != expected else None

    rows = [
        (version, case, product)
        for version in VERSIONS
        for case in (*cases, *INCOMING)
        for product in ("CLI", "LSP")
    ]
    with ThreadPoolExecutor(max_workers=3) as pool:
        mismatches = [result for result in pool.map(replay, rows) if result is not None]
    if mismatches:
        for row, count, expected in mismatches:
            print(f"{' '.join(row)} had {count} W220, expected {expected}", file=sys.stderr)
        raise SystemExit(1)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--tcl-bin-dir", type=Path, required=True)
    parser.add_argument("--cli", type=Path)
    parser.add_argument("--server", type=Path)
    parser.add_argument("--outdir", type=Path)
    parser.add_argument("--native-only", action="store_true")
    args = parser.parse_args()
    repo = args.repo.resolve()
    cli = (args.cli or repo / "target/debug/tcl").resolve()
    server = (args.server or repo / "target/debug/tcl-lsp-server").resolve()
    if args.outdir:
        args.outdir.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="c221-workspace-") as directory:
        root = Path(directory).resolve()
        cases = fixtures(root)
        verify_native(root, cases, args.tcl_bin_dir.resolve())
        if not args.native_only:
            verify_products(root, cases, repo, cli, server, args.outdir)


if __name__ == "__main__":
    main()
