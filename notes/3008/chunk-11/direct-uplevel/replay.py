import argparse
import json
from pathlib import Path
import subprocess
import tempfile

parser = argparse.ArgumentParser(description="Replay literal uplevel source frames across the applicable Tcl pins.")
parser.add_argument("checkout", type=Path, help="product checkout with a fresh debug tclvm binary")
parser.add_argument("tcl_bin", type=Path, help="directory with the manifest-pinned Tcl shells")
parser.add_argument("output", type=Path, help="path for the JSON receipt")
args = parser.parse_args()


def run(command, entry, fixture):
    if entry == "file":
        command = [*command, fixture.name]
        stdin = None
    elif entry == "stdin":
        stdin = fixture.read_bytes()
    else:
        stdin = f"source {{{fixture.name}}}\n".encode()
    result = subprocess.run(
        command, cwd=fixture.parent, input=stdin, capture_output=True, check=False, timeout=60,
    )
    return {"status": result.returncode, "stdout": result.stdout.decode(), "stderr": result.stderr.decode()}


fixture = Path(__file__).with_name("shared-substitution.tcl")
tclvm = args.checkout.resolve() / "target/debug/tclvm"
rows = []
with tempfile.TemporaryDirectory() as directory:
    script = Path(directory) / "script.tcl"
    script.write_bytes(fixture.read_bytes())
    for profile, patchlevel in (("8.5", "8.5.19"), ("8.6", "8.6.18"), ("9.0", "9.0.5"), ("9.1", "9.1.0")):
        for entry in ("file", "stdin", "source"):
            native = run([args.tcl_bin.resolve() / f"tclsh{profile}"], entry, script)
            vm = run([tclvm, "--tcl-version", profile], entry, script)
            rows.append(dict(patchlevel=patchlevel, entry=entry, native=native, vm=vm, match=vm == native))

head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=args.checkout).strip()
args.output.write_text(json.dumps(dict(product=head, comparisons=rows), indent=2) + "\n")
matched = sum(row["match"] for row in rows)
print(f"{matched}/{len(rows)} literal uplevel frame comparisons match C Tcl")
raise SystemExit(matched != len(rows))
