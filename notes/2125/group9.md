# #2125 — group 9 (2026-12-08)

Base `origin/rust` 79857da2; worktree `/home/user/wt-2125`, branch `claude/group9-2125`.

## Remaining case reproduced

nocase84.tcl:
```tcl
puts [catch {lsort -nocase {b A}} m]
puts $m
puts [catch {lsearch -nocase {b A} a} m]
puts $m
puts [lsort -nocase {b A}]
```
tclsh 8.4.20: `1`, `bad option "-nocase": must be -ascii, -command, -decreasing, -dictionary,
-increasing, -index, -integer, -real, or -unique`, `1`, the lsearch list, then the script error.
Fresh `tclvm --tcl-version 8.4` (rust 79857da2): `0`, `A b`, `0`, `1`, `A b`.
`tcl diag --dialect tcl8.4` already reports W004 at 1-based 1:20, 3:22 and 5:13 (0-based 0:19,
2:21, 4:12); `tcl opt --dialect tcl8.4` leaves the program alone (optcmp SAME on 8.4 and 8.5).

The cause is wider than `-nocase`: `tcl-cmd-core` lsort/lsearch carried one option table (9.x)
for every release, so 8.4 also took `lsort -indices`, `lsearch -index/-subindices/-bisect/-stride`,
8.5 took `lsort -stride` and `lsearch -bisect/-stride`, 8.6 took `lsearch -stride`, every "must be"
enumeration listed 9.x options, and 8.4 read `lsearch -no` as ambiguous where 8.4 resolves it to
`-not`. Per-release option lists from the oracles are in oracle-lsort-lsearch-options.txt.

## Fix

Shared owner `rust/tcl-cmd-core/src/{lsort,lsearch}.rs` (contract row "option words /
subcommands": option surface per release), following the existing `switch`/`regsub`/`exec`
per-release C `options[]` tables. lsort: 8.4 base; 8.5 adds `-indices`, `-nocase`; 8.6 `-stride`.
lsearch: 8.4 base; 8.5 adds `-index`, `-nocase`, `-subindices`; 8.6 `-bisect`; 9.0 `-stride`.
Dispatch is by option name, as `switch` does. Both engines call these cores with their release.

## Tests (watched failing first)

- `tcl-vm-cli/tests/script_errors.rs::lsort_and_lsearch_take_the_options_of_their_release` runs the
  `tclvm` binary on all five releases; expected text generated from the tclsh oracles. Without
  the cmd-core change: 8.4 left `0 A b…` vs right `1 bad option "-nocase"…`. With it: ok.
- `runtime/rust/tests/list_option_release_surface.rs` (standalone engine, two tests). Without
  the change both fail (8.4 `(Ok, "A b")`; 8.5 `lsearch -bisect` Ok). With it: 2 passed.
  Command: `cd runtime/rust && TCL_TOMMATH_DIR=…/tmp/tcl9.0.5/libtommath cargo test --locked
  --features engine --test list_option_release_surface`.

## Product comparison (fresh tclvm 21:28 UTC vs tclsh, stdout+stderr+exit)

surface.tcl (12 rows), rows.tcl (8 rows), nocase84.tcl and unicode_esc.tcl (the issue's
non-ASCII `-nocase` witnesses written with `É`/`é`): 20/20 SAME on 8.4.20–9.1.0.
The same witnesses with literal É/é differ on 8.4–8.6 only because tclsh 8.x reads the script in
the system encoding (C locale here) — the #2129 axis, not `-nocase`.

## Rebased run (2026-12-09)

Product commit 8de19fb886 on `rust` c15ee09e0a, PR #2876.
- Failing first again on this base (`lsort.rs`/`lsearch.rs` from `origin/rust`, tests kept):
  tclvm test failed on 8.4 (`0 A b` vs `1 bad option "-nocase"…`); runtime/rust both tests failed
  (8.4 `(Ok, "A b")`).
- Suites: tcl-cmd-core 203, tcl-vm 1752, tcl-vm-cli 44, runtime/rust (engine) 1031 passed.
- Fresh tclvm vs tclsh 8.4.20–9.1.0 on surface/rows/nocase84/unicode_esc: 20/20 SAME.
- `make rust-check`, `make prep-pr`: passed.
