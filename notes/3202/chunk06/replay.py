"""Compare native creation of a TclOO class with its LSP document symbol."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

RELEASES = {"8.6": "8.6.18", "9.0": "9.0.5", "9.1": "9.1.0"}
DEFINITION_MEMBERS = {
    "unvisited-proc": "    foreach x {} {error unexpected}\n    proc ::T::helper {} {error stop}",
    "single-member": "    superclass oo::class",
    "multiple-members": "    superclass oo::class\n    method sample {} {return sample}",
    "registry-members": (
        "    supe oo::class\n"
        "    forward echo list\n"
        "    export sample\n"
        "    self method sample {} {return sample}\n"
        "    method sample {} {return sample}"
    ),
    "malformed-member": "    superclass ::NoSuchSuperclass\n    proc ::T::helper {} {error unreachable}",
}
EXPECTED_CLASS = {"single-member", "multiple-members", "registry-members"}

PREAMBLE = """namespace eval ::T {}
oo::class create ::T::Mother {superclass oo::class}
proc ::T::normalize {namespace qualname} {
    if {![string match ::* $qualname]} {
        set qualname ${namespace}::$qualname
    }
    regsub -all {::+} $qualname "::"
}
proc ::T::mkdialect {name} {
    set space [normalize [uplevel 1 {namespace current}] $name]
    ::T::Mother create ${space}::class {superclass ::T::Mother}
}
proc ::helper {} {return done}
"""
SUFFIX = """proc ::T::prefix {} {helper}
::T::prefix
proc ::T::helper {} {error stop}
::T::mkdialect ::T::D
::T::D::class create ::W {}
"""
SOURCE_DRIVER = """set code [catch {source [lindex $argv 0]} result]
puts [list $code [info object isa class ::W]]
"""

def run(argv, *, cwd=None, stdin=None):
    output = subprocess.run(
        argv, input=stdin, capture_output=True, text=True, cwd=cwd,
        env={**os.environ, "LC_ALL": "C.UTF-8"}, timeout=30,
    )
    if output.returncode or output.stderr:
        raise SystemExit(f"{argv}: {output.returncode} {output.stdout} {output.stderr}")
    return output.stdout

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--checkout", required=True, type=Path)
    parser.add_argument("--server", required=True, type=Path)
    parser.add_argument("--tcl-bin", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    commit = run(["git", "rev-parse", "HEAD"], cwd=args.checkout).strip()
    probe = args.checkout / ".claude/skills/tcl-probe/tcl_probe.py"
    rows = []
    with tempfile.TemporaryDirectory(dir=args.output.parent) as temp:
        directory = Path(temp)
        driver = directory / "source.tcl"
        driver.write_text(SOURCE_DRIVER)
        for release, patchlevel in RELEASES.items():
            shell = args.tcl_bin / f"tclsh{release}"
            actual_patchlevel = run([shell], stdin="puts [info patchlevel]\n").strip()
            if actual_patchlevel != patchlevel:
                raise SystemExit(f"{shell}: expected {patchlevel}, got {actual_patchlevel}")
            for case, members in DEFINITION_MEMBERS.items():
                workspace = directory / case
                workspace.mkdir(exist_ok=True)
                script = workspace / "class.tcl"
                script.write_text(PREAMBLE + f"oo::class create ::T::Other {{\n{members}\n}}\n" + SUFFIX)
                native = run([shell, driver, script]).strip()
                expected = "0 1" if case in EXPECTED_CLASS else "1 0"
                if native != expected:
                    raise SystemExit(f"Native control drift: {patchlevel} {case} expected {expected}, got {native}")
                lsp = json.loads(run([
                    sys.executable, probe, "lsp", "symbols", script,
                    "--server-bin", args.server, "--language-id", f"tcl{release}",
                    "--require-fresh", "--json",
                ], cwd=args.checkout))
                symbols = lsp["result"]["symbols"]
                present = any(s["path"] in ("W", "::W") and s["kind"] == "Class" for s in symbols)
                rows.append(dict(
                    patchlevel=patchlevel, case=case, native=native, present=present,
                    matches=present == (case in EXPECTED_CLASS), lsp=lsp,
                ))
    missed = [row for row in rows if not row["matches"]]
    args.output.write_text(json.dumps(dict(commit=commit, cases=rows), indent=2) + "\n")
    print(f"{commit} {len(rows) - len(missed)}/{len(rows)} symbol comparisons matched")
    for row in missed:
        print(row["patchlevel"], row["case"], row["native"], row["present"])
    return bool(missed)

if __name__ == "__main__":
    raise SystemExit(main())
