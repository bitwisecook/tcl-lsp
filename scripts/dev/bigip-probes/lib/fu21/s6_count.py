# SPDX-License-Identifier: AGPL-3.0-or-later
"""STATE-6 follow-up: `table keys` count forms and whether they refresh idle timers.

HTTP/1.1 virtual with no pool; the rule answers every request locally and logs
`FU21|S6C|`. Subtable names carry the probe prefix and are deleted at the end.

Part 1 (count comparison): an empty subtable and a populated one (two keys:
`kE` with an empty value, `kM` with a marker), each read with
`llength [table keys -subtable S]`, `table keys -subtable S -count`, and the
`-notouch` spellings of both.

Part 2 (idle behaviour): fresh subtables L, C, X with idle 6 s, lifetime 30 s.
At +3 s only L gets `llength [table keys -subtable L]` and only C gets
`table keys -subtable C -count`; X is not read. Membership is observed with
`table keys -subtable S -notouch` at +8 s (after the original idle deadline,
before lifetime) and at +10.5 s (after a refreshed deadline of +9 s).

Part 3: as part 2 with `llength [table keys -subtable L -notouch]`. The
combined `table keys -subtable S -notouch -count` (either option order) is
rejected at rule load ("mismatch option"), so in part 3 C is not read.
"""

from __future__ import annotations

import argparse
import subprocess
import time

from lab import PREFIX, Run, write_conf

VIP_PORT = 19956
CASE = "STATE-6-count-touch"
N = PREFIX + "s6c_"


RULE = r"""ltm rule /Common/%(n)srule {
when HTTP_REQUEST {
    set op [lindex [split [HTTP::path] /] 2]
    set st [URI::query [HTTP::uri] st]
    set t [clock clicks -milliseconds]
    set out ""
    switch -- $op {
        set {
            set c1 [catch {table set -subtable $st kE "" 6 30} r1]
            set c2 [catch {table set -subtable $st kM "marker_$st" 6 30} r2]
            set out "set kE=$c1/<$r1> kM=$c2/<$r2>"
        }
        count {
            set c1 [catch {table keys -subtable $st} r1]
            set c2 [catch {llength [table keys -subtable $st]} r2]
            set c3 [catch {table keys -subtable $st -count} r3]
            set c4 [catch {table keys -subtable $st -notouch} r4]
            set c5 [catch {llength [table keys -subtable $st -notouch]} r5]
            set out "keys=$c1/<$r1> llength_keys=$c2/<$r2> keys_count=$c3/<$r3> keys_notouch=$c4/<$r4> llength_keys_notouch=$c5/<$r5>"
        }
        list { set c [catch {llength [table keys -subtable $st]} r]; set out "llength_keys=$c/<$r>" }
        cnt { set c [catch {table keys -subtable $st -count} r]; set out "keys_count=$c/<$r>" }
        listnt { set c [catch {llength [table keys -subtable $st -notouch]} r]; set out "llength_keys_notouch=$c/<$r>" }
        obs {
            set c [catch {lsort [table keys -subtable $st -notouch]} r]
            set out "members_notouch=$c/<$r>"
        }
        del { set c [catch {table delete -subtable $st -all} r]; set out "delete_all=$c/<$r>" }
        default { set out "unknown op" }
    }
    log local0. "FU21|S6C|t=$t|tmm=[TMM::cmp_unit]|op=$op|st=$st|$out"
    HTTP::respond 200 content "$op $st $out\n" Connection close
}
}
"""


def req(run: Run, t0: float, op: str, st: str) -> None:
    p = subprocess.run(
        ["curl", "-sS", "-m", "5", f"http://192.168.9.24:{VIP_PORT}/s6/{op}?st={st}"],
        check=False,
        capture_output=True,
        text=True,
    )
    run.w(
        f"client t=+{time.time() - t0:6.3f}s {op} {st}: {(p.stdout + p.stderr).strip()}"
    )


def at(t0: float, when: float) -> None:
    d = t0 + when - time.time()
    if d > 0:
        time.sleep(d)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--reps", type=int, default=2)
    a = ap.parse_args()
    run = Run(CASE, "STATE-6 table keys count forms and idle refresh")
    run.inventory()
    run.section("setup")
    for kind, name, text in [
        ("ltm rule", f"{N}rule", RULE % {"n": N}),
        (
            "ltm virtual",
            f"{N}vs",
            (
                f"ltm virtual /Common/{N}vs {{\n    destination 192.168.9.24:{VIP_PORT}\n    ip-protocol tcp\n"
                f"    mask 255.255.255.255\n    profiles {{ /Common/tcp {{ }} /Common/http {{ }} }}\n"
                f"    rules {{ /Common/{N}rule }}\n    source 0.0.0.0/0\n}}\n"
            ),
        ),
    ]:
        ok, _ = run.merge(kind, name, write_conf(CASE, f"{name}.conf", text))
        if not ok:
            raise SystemExit(f"{name} rejected")

    subtables: list[str] = []

    for rep in range(1, a.reps + 1):

        def st(suffix, repetition=rep):
            return f"{N}r{repetition}_{suffix}"

        run.section(f"part 1 rep {rep}: count forms on empty and populated subtables")
        mark = run.log_mark()
        t0 = time.time()
        for op, s in [("count", st("empty")), ("set", st("pop")), ("count", st("pop"))]:
            req(run, t0, op, s)
        subtables += [st("empty"), st("pop")]
        run.log_since(mark, "FU21\\|S6C\\||TCL error")

        for part, (lop, cop) in ((2, ("list", "cnt")), (3, ("listnt", None))):
            run.section(
                f"part {part} rep {rep}: L={lop} C={cop} X=no read; idle 6 s lifetime 30 s"
            )
            L, C, X = st(f"p{part}L"), st(f"p{part}C"), st(f"p{part}X")
            subtables += [L, C, X]
            mark = run.log_mark()
            t0 = time.time()
            for s in (L, C, X):
                req(run, t0, "set", s)
            for s in (L, C, X):
                req(run, t0, "obs", s)
            at(t0, 3.0)
            req(run, t0, lop, L)
            if cop:
                req(run, t0, cop, C)
            at(t0, 8.0)
            for s in (L, C, X):
                req(run, t0, "obs", s)
            at(t0, 10.5)
            for s in (L, C, X):
                req(run, t0, "obs", s)
            run.log_since(mark, "FU21\\|S6C\\||TCL error")

    run.section("delete lab subtables")
    mark = run.log_mark()
    t0 = time.time()
    for s in subtables:
        req(run, t0, "del", s)
        req(run, t0, "obs", s)
    run.log_since(mark, "FU21\\|S6C\\|.*op=(del|obs)")


if __name__ == "__main__":
    main()
