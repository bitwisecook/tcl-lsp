"""Run each issue program, then its `tcl opt` rewrite, under each tclsh.

usage: replay.py TCL TCLSH_DIR
"""

import subprocess
import sys
import tempfile
from pathlib import Path

BUMP = "proc bump {n} {upvar 1 $n v; incr v}\n"
TAIL = "\nset g 1\nc\nputs $g\n"
CMP = "proc cmp {a b} {incr ::g; string compare $a $b}\n"
C273 = {
    "forwarded": BUMP + "proc wrap {n} {bump $n}\nproc c {} {wrap ::g}" + TAIL,
    "direct": BUMP + "proc c {n} {bump $n}\nset g 1\nc ::g\nputs $g\n",
    "two-deep": BUMP + "proc w1 {n} {bump $n}\nproc w2 {n} {w1 $n}\nproc c {} {w2 ::g}" + TAIL,
    "upvar-2": "proc deep {n} {upvar 2 $n v; incr v}\nproc mid {n} {deep $n}\nproc c {} {mid ::g}" + TAIL,
}
C274 = {
    "variable": BUMP + "proc c {} {set n ::g; bump $n}" + TAIL,
    "substitution": BUMP + "proc c {} {bump ::[set x g]}" + TAIL,
    "lindex": BUMP + "proc c {} {bump [lindex {::g} 0]}" + TAIL,
    "uplevel": BUMP + "proc c {} {uplevel #0 {bump g}}" + TAIL,
}
C332 = {
    "relative": "namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\n"
    "proc q {} {set ns::n 1; ns::inc; return $ns::n}\nputs [q]\n",
}
I3287 = {
    "lsort": CMP + "proc c {} {lsort -command cmp {a b}}" + TAIL,
    "lsort-list": CMP + "proc c {} {lsort -command [list cmp] {a b}}" + TAIL,
    "lsort-variable": CMP + "proc c {} {set k cmp; lsort -command $k {a b}}" + TAIL,
    "after": BUMP + "proc c {} {after 0 {bump ::g}; update}" + TAIL,
    "write-trace": BUMP + "proc t {args} {bump ::g}\nset w 0\ntrace add variable w write t\n"
    "proc c {} {set ::w 1}" + TAIL,
}
SINCE_85 = {
    "lambda": "proc c {} {apply {{} {incr ::g}}}" + TAIL,
    "lambda-upvar": "proc c {} {apply {{} {upvar #0 g v; incr v}}}" + TAIL,
    "lambda-nested": "proc c {} {apply {{} {apply {{} {incr ::g}}}}}" + TAIL,
    "lsort-lambda": "proc c {} {lsort -command {apply {{a b} {incr ::g; string compare $a $b}}} {a b}}" + TAIL,
    "lsort-expanded": CMP + "proc c {} {set o {-command cmp}; lsort {*}$o {a b}}" + TAIL,
}
SINCE_86 = {"coroutine": "proc w {} {incr ::g}\nproc c {} {coroutine k w}" + TAIL}
GROUPS = [
    ("C273", "8.4", C273),
    ("C274", "8.4", C274),
    ("C332", "8.4", C332),
    ("#3287", "8.4", I3287),
    ("#3287", "8.5", SINCE_85),
    ("#3287", "8.6", SINCE_86),
]
RELEASES = ["8.4", "8.5", "8.6", "9.0", "9.1"]
PROFILES = ["standard", "full", "aggressive"]


def run(tclsh: Path, script: Path) -> tuple[int, str]:
    done = subprocess.run([tclsh, script], capture_output=True, text=True, timeout=30)
    return done.returncode, done.stdout


def main() -> int:
    tcl, tclshs = Path(sys.argv[1]), Path(sys.argv[2])
    runs = wrong = 0
    with tempfile.TemporaryDirectory() as scratch:
        for key, first, programs in GROUPS:
            for name, source in programs.items():
                original = Path(scratch, "original.tcl")
                original.write_text(source)
                bad = []
                for release in RELEASES[RELEASES.index(first) :]:
                    tclsh = tclshs / f"tclsh{release}"
                    want = run(tclsh, original)
                    assert want[0] == 0, (name, release, want)
                    for profile in PROFILES:
                        opt = [tcl, "opt", "--profile", profile, "--dialect", f"tcl{release}", original]
                        rewritten = Path(scratch, "rewritten.tcl")
                        rewritten.write_text(subprocess.run(opt, capture_output=True, text=True, check=True).stdout)
                        runs += 1
                        if (got := run(tclsh, rewritten)) != want:
                            wrong += 1
                            bad.append(f"{release}/{profile}: {want[1]!r} became {got[1]!r}")
                print(f"{key:6} {name:15} {'ok' if not bad else 'WRONG ' + '; '.join(bad[:2])}")
    print(f"{runs} runs, {wrong} wrong")
    return wrong > 0


if __name__ == "__main__":
    sys.exit(main())
