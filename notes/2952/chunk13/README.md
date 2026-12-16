# #2952 compiled return baseline

The optimizer fix from PR #3047 is on `rust` at `c700a85c8`. The codegen
baseline is a fresh build of `df34b7b46b0b44f0dd4c3923722d75fd8ec7a32b` using
`cargo build --locked -p tcl-cli -p tcl-vm-cli --bin tcl --bin tclvm`.

The [reported fixture](../../2822/follow-up/computed-return.tcl) returns 41 in
each case on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All 20 native file
and `source` runs of the report and [extra controls](computed-return-controls.tcl)
exit 0 with empty stderr. Sourcing returns an empty result. The extra controls
exercise a quoted computed name, a substituted element key, a large dynamic
amount, a computed namespace qualifier, literal names with braces or escapes,
and evaluation order with a command substitution in each argument.
[Native receipt](replay-native.txt)

The fresh TclVM reports a missing variable for the two reported returns on 8.4
and returns 1 for both on 8.5–9.1. The statement and literal-return controls
still return 41. The CLI regression script fails on all five product profiles
before the fix. [Product receipt](baseline-vm.txt)

`tcl dis --dialect tcl9.1 computed-return.tcl` shows local slots spelled
`$name` and `${name}(k)`. The 8.4 compile-debug trace and four later pinned
native disassemblies load the name argument and increment using
`incrStkImm`. For the computed array base they append the literal `(k)` first.
The literal array control uses the array slot and a stack key in C Tcl.

Regression commit `b3bb52cfc` is on `codex/2.2.8-13-2952`. The product test
is `cargo test -p tcl-vm-cli --test top_level_e2e returned_increment_uses_the_substituted_variable_name`.

## Candidate replay

Pushed candidate `f57e7500ef0a0c5c7df3ef1d611595ebd01e0135` merges
`rust` `3cc1251de`. The inline increment emitter evaluates computed targets
with the ordinary word emitter, then uses the existing name-on-stack
increment. Literal locals still use their original local-slot path.

The TclVM CLI regression failed on the baseline at the 8.4 missing `$name`
read and passed on the candidate across all five profiles. All 20 fresh
TclVM file and source comparisons match the corresponding pinned Tcl exit
status, stdout, stderr and result. The ordered control prints
`order {target amount}`, with one evaluation of each word. Independent code
review found no C217 blocker. [Candidate receipt](candidate-vm.txt)

At candidate `f57e7500e`, `make rust-check` and `make prep-pr` both passed.
The latter covers the installer, editor setup and typechecking, formatting,
regeneration and 30 targeted Rust smoke tests. The successful run used
workspace npm, Playwright and uv cache paths after the initial sandboxed
cache writes failed.

Refreshed `make rust-check` and `make prep-pr` passed at `ddae38d18`,
including all 30 smoke tests. [PR #3063](https://github.com/bitwisecook/tcl-lsp/pull/3063)
opened at `09befec46` after merging `rust` `e48bf4fc3` under Q05.5.
GitHub CI, review and the clean merge replay remain pending.

Repeat the TclVM comparison with `python3 replay-2952.py /path/to/tclvm
--reference /path/to/reference-bin`. The reference directory contains the
five manifest-pinned `tclsh<major.minor>` binaries.

## Clean merged replay

[PR #3063](https://github.com/bitwisecook/tcl-lsp/pull/3063) passed all eight
required checks on `09befec46`. The exact-head Codex review found no issues
and no inline threads. The ordinary merge landed at
`8fd3a91910e491555a81da4e7985c765c16b0ff7`.

A clean checkout with an empty isolated Cargo target built `tcl` and
`tclvm`. The two fixtures in file and `source` mode matched all 20 pinned
runs for Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0, including stdout,
stderr, exit status, and the reported `source` result. The ordered fixture
reported `order {target amount}` on all five releases. Fresh disassembly
uses two `incrStkImm` instructions in the report on each release. The
five-profile `tcl_probe.py diag --require-fresh --show-suppressed` run had
no freshness warnings and reported O100 and W212 only.

[Merged pinned runtime results](merged-8fd3a9191/2952-merged-pinned-replay.txt) ·
[Fresh merged CLI results](merged-8fd3a9191/2952-merged-fresh-probe.json) ·
[Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2952#issuecomment-7782495092)

The focused CLI integration regression also passed from the clean merged
checkout. [Regression output](merged-8fd3a9191/2952-merged-regression.log)

## 20:05Z check-in handoff

The steward’s independent validation passed at `8fd3a919`. It reproduced all 20 exact comparisons and 129 of 135 extended comparisons. The six extended mismatches predate the fix and are filed under #3071. [Validation](../../release-2.2.8/validation/chunk-13/REPORT.md)

[Gate logs and additional receipts](handoff-evidence/)
