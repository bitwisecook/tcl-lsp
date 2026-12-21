import argparse
import difflib
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument("reference", type=Path)
parser.add_argument("tclvm", type=Path)
parser.add_argument("standalone", type=Path)
parser.add_argument("eval_control", type=Path)
args = parser.parse_args()

fixture_dir = Path.cwd() / "rust/tcl-vm/tests/data/tclsh_parity"
fixtures = [
    fixture_dir / f"interp_cancel_{name}.tcl"
    for name in (
        "completion", "unwind_options", "compiled_catch",
        "compiled_phases", "inline_stack",
    )
] + [args.eval_control.resolve()]

def run(command, fixture):
    return subprocess.run(
        [*command, fixture], capture_output=True, timeout=30, check=False,
    )

passes = attempts = 0
for release in ("8.4", "8.5", "8.6", "9.0", "9.1"):
    for fixture in fixtures:
        expected = run([args.reference / f"tclsh{release}"], fixture)
        for product, command in (
            ("TclVM", [args.tclvm, "--tcl-version", release]),
            ("standalone", [args.standalone, "--quiet", "--tcl-version", release]),
        ):
            actual = run(command, fixture)
            streams = ("returncode", "stdout", "stderr")
            matches = all(getattr(expected, stream) == getattr(actual, stream) for stream in streams)
            attempts += 1
            passes += matches
            print(
                f"{fixture.name} Tcl {release} {product}: "
                f'{"MATCH" if matches else "DIFFER"} '
                f"(tclsh {expected.returncode}, product {actual.returncode})",
                flush=True,
            )
            if not matches:
                for stream in ("stdout", "stderr"):
                    native = getattr(expected, stream).decode(errors="replace").splitlines(keepends=True)
                    observed = getattr(actual, stream).decode(errors="replace").splitlines(keepends=True)
                    print("".join(difflib.unified_diff(native, observed, f"tclsh/{stream}", product)), end="")
print(f"{passes}/{attempts} matched")
raise SystemExit(passes != attempts)
