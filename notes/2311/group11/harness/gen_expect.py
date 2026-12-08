"""Render a tclsh_parity <name>.expect from the pinned C Tcl releases.

Mirrors rust/tcl-vm/tests/tclsh_parity_e2e.rs::tclsh_output: the file entry
appends stderr only on failure; the stdin entry appends '--- stderr\n' + stderr
whenever stderr is non-empty.
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path("/home/user/tcl-lsp/tmp")
RELEASES = [("8.4", "8.4.20"), ("8.5", "8.5.19"), ("8.6", "8.6.18"), ("9.0", "9.0.5"), ("9.1", "9.1.0")]


def run(script: bytes, full: str, entry: str) -> bytes:
    env = {k: v for k, v in os.environ.items() if k != "TCL_LIBRARY"}
    env.update(TCL_LIBRARY=str(ROOT / f"tcl{full}/library"), LANG="C.UTF-8", LC_ALL="C.UTF-8")
    tclsh = str(ROOT / f"tcl{full}/unix/tclsh")
    with tempfile.TemporaryDirectory() as tmp:
        Path(tmp, "parity.tcl").write_bytes(script)
        if entry == "file":
            p = subprocess.run([tclsh, "parity.tcl"], cwd=tmp, env=env, capture_output=True, stdin=subprocess.DEVNULL)
            return p.stdout + (p.stderr if p.returncode else b"")
        p = subprocess.run([tclsh], cwd=tmp, env=env, capture_output=True, input=script)
        return p.stdout + (b"--- stderr\n" + p.stderr if p.stderr else b"")


def main() -> None:
    script = Path(sys.argv[1]).read_bytes()
    out = bytearray()
    for short, full in RELEASES:
        for entry in ("file", "stdin"):
            out += f"==== {short} {entry} ====\n".encode()
            out += run(script, full, entry)
    sys.stdout.buffer.write(bytes(out))


if __name__ == "__main__":
    main()
