# #2371 — group 6

Cases c0–c7 (`oracle.txt`): pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 raise `can't read "x"` for c0
(exact report), c1 (`unset -nocomplain`), c2 (`return $x`), c6 (unset inside the guard, read after the `if`)
and c7 (`$c && [info exists x]` guard, `p 1`), and run c3 (guard only), c4 (unset before the guard), c5 (unset
then set inside the guard).

Baseline rust 79857da2 (`base-cli.txt`, fresh CLI tcl8.6/tcl9.0): no W210 on c0–c2; controls clean.
c6 and c7 on the same base binary: only I230 (line 3), no W210 — the phi incoming from the guarded
block is exempted by name in `helpers.rs` (`PhiUndef` walk), the third copy of the same guard exemption.

Archived draft `worktrees/tcl-guard-unset-2371.patch` (= `patches/2371/candidate.patch`, base 559c1d2a,
Cargo never run): its two dataflow.rs hunks apply cleanly to current rust. Each guard exemption (statement
read, guarded `return`) yields to the existence rung's `Unbound` point fact. The draft missed the third copy
of the same exemption (phi incoming from a guarded predecessor, `helpers.rs`), which c6/c7 reach; it now
yields to the rung's exit fact for that predecessor the same way.

## Red, then green (branch `claude/group6-2371`, base rust ad097fb3)

Red (source fix stashed, tests kept):

    cargo test -p tcl-cli --test value_transfers_cli existence_guard_does_not_cover_a_later_unset
      tcl8.6: proc p {} {...}  left: []  right: [5]          FAILED
    cargo test -p tcl-lsp-server --test e2e existence_guard_does_not_cover_a_later_unset
      left: {}  right: {4}                                   FAILED

`red-cli.txt`: `w210.py` (= `tcl_probe.py diag --dialect tcl8.6 --dialect tcl9.0 --require-fresh
--show-suppressed --oracle --json`) on the red build: no W210 on c0, c1, c2, c6, c7.

Green: both tests pass; `green-cli.txt` W210 at c0 5:14, c1 5:14, c2 5:16, c6 6:10, c7 6:10 (1-based), controls
c3–c5 clean, on tcl8.6 and tcl9.0; `green-lsp.txt` (settled, fresh server) the same reads 0-based.

Edges (`green-extra-cli.txt`, `base-extra-cli.txt`, base binary 79857da2):
- c8 (`if {$c} {unset x}` inside the guard): no W210 before or after. The rung holds `x` may-bound there and
  the exemption only yields to `Unbound`; a conservative miss, as the issue asks for the definite case.
- c9 (`catch {puts $x}` after the unset): W210 now, as the same read without the guard (u9, u9b) already
  reports on base — existing policy for a read under `catch`; the fix only removes the guard's masking.
- c10 (`global g` guarded, unset, read): no W210 before or after, though the unguarded u10 reports. The KCS
  note documents that a guard on a `global`/`upvar` name is not narrowed; the rung does not hold the linked
  place unbound. Residual, out of this issue's shape.
- c11 (array element after `unset a`), c12 (top level): W210 now; all pinned releases raise.
- c13 (second guard after the unset): clean; the guard is always false (I230) and the read unreachable.

No rewrite changes: the touched code is only read by `analyser/diagnostics` (W210/W213), and nothing outside
diagnostics reads W210 but tests.

Corpus: `corpus-narrow.txt`, the 51 tcllib-2.0 / Tcl 8.6.18 and 9.0.5 / Tk 8.6.18 library files (< 2500 lines) in
which one literal name is both `info exists`-tested and `unset`. `w210diff.sh` (`tcl diag --json --dialect
tcl8.6`, W210/W213 rows) base 79857da2 vs the fixed binary: no differences on any of the 51.

## PR

https://github.com/bitwisecook/tcl-lsp/pull/2827 — one commit, head cd89050c, base rust ad097fb3. Gates (one Cargo
command at a time): tcl-compiler 69 binaries 10522 passed 0 failed; tcl-cli 19 / 349 / 0; tcl-lsp-server 7 / 2475 /
0; `make rust-check` and `make prep-pr` exit 0 (rerun after a container restart and a full disk interrupted the
first run; the suite results above were already in). Merges cleanly with rust f427bca5.
