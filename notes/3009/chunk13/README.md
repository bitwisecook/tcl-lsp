# #3009 bytecode and replay baseline

Built clean `rust` `3cc1251deedde14edd4d6719ba40f47940fcc28e` with
`cargo build --locked -p tcl-cli -p tcl-vm-cli --bin tcl --bin tclvm`.
The Tcl reference shells came from `make ensure-tcl-deps` at 8.4.20,
8.5.19, 8.6.18, 9.0.5 and 9.1.0. The 8.4 disassembly uses its
compile-debug trace. [Native layout and runtime summary](summary.txt)

- C26 passes on merged `rust`. The bytecode-compare skill reports all nine
  `append-scalar` instructions identical to Tcl 9.1 after normalisation:
  the procedure starts with `push` at PC 0, `appendScalar` at PC 5 and
  `done` at PC 10. The top-level `invokeStk` is at PC 20. The existing
  9.0/9.1 CLI operand-width regression passes. Width layout landed in
  `ce7d9f45f`.
- C126 and C127 reproduce. TclVM's 9.1 `while` back edge jumps from PC 17
  to PC 5; Tcl jumps to PC 11 past the padding. The blank `for` next
  contributes six extra nops. Native 9.1 keeps comment-only and
  semicolon-only next clauses' padding.
- C129 reproduces on all five releases. The product reports the enclosing
  `return [expr ...]` instead of the nested expression command for both
  constant and dynamic division by zero.
- C130 reproduces. Four fresh CLI listings of one six-loop procedure give
  four different full listings and one listing with standalone label
  comments removed.
- C131 passes on merged `rust` for 8.6–9.1. The compact procedure loses
  every marker while the invoke and noncompact expression controls retain
  them. Tcl 8.5 still keeps the compact procedure's marker. The compaction
  owner landed through #2875 at `716d054e8`.
- C133 reproduces on 8.5–9.1, with stale expression results in value
  position and repeated output or traces in statement position. The
  8.4 controls retain the original binding as native Tcl does.
- C166's original foreach and three procedure/eval controls match 20/20.
  The same mutation in an inline top-level while still skips the second
  iteration on 8.5–9.1. The implicit replay continuation scans past the
  loop condition while looking for the next command. [While witness](c166-top-level-while.tcl)
  [While replay](c166-while-baseline.txt)

[Product red test](3009-product-regressions-red.log) ·
[Runtime baseline receipts](3009-runtime-baseline.txt) ·
[Layout witnesses](layout.tcl)

## Candidate replay

Fresh `tcl` and `tclvm` binaries at `7d6776834` matched all 55 native
executions for folded and dynamic expression errors, nested command replay
and retained argument values, and foreach and while continuation. Each
comparison checked stdout, stderr and process exit status. Tcl 8.4 still
runs the original bindings for its release. Tcl 8.5–9.1 execute the
replacement binding after one trace, and both while iterations complete.
[Candidate executions](runtime-candidate.txt)

All 114 CLI, compiler corpus and VM tests passed on that candidate. An
existing Tcl 9.1 layout regression keeps the now-deterministic generated
fore​ach labels stable across process launches. The rerun of the Rust gate
uses `71e7e0d88`, which moves the blank-next predicate out of `lower_for`
to satisfy Clippy's function-length limit.

Review reproduced an additional stale value in two top-level substitutions
on TclVM 8.5–9.1. The fail-first regression at `0f10469bb` reproduced the
8.5 stale result. Candidate `cf68bdc5d`, synced to `566b5b4cf`, covers
both direct cases with the same nested replay owner. It passed 224 focused
CLI, compiler corpus and VM tests. All 65 pinned Tcl executions matched
for stdout, stderr and process exit status on a fresh TclVM.
[Direct regression](direct-replay-red.log) · [Candidate results](runtime-direct-candidate.txt)

The `bytecode-compare` skill used the live candidate CLI for each of the
five pinned reference versions. For Tcl 9.1, the three selected corpus
snippets `append-scalar`, `while-simple` and `for-loop` match all 9, 15 and
21 normalised instructions respectively. The receipt includes differences
on older releases outside those exact layout rows. The five-release
fresh CLI probe also passed. [Skill output](live-bytecode-compare.txt)

Run the pinned TclVM comparison from this directory.

```sh
python3 replay.py 3009 /path/to/tclvm --reference /path/to/reference-bin
```

This repeats all 65 runtime comparisons.

[PR #3064](https://github.com/bitwisecook/tcl-lsp/pull/3064) is open at
`45d5b5afe143eaa9058c3deecf70e941b32d71ac`, synced to `rust` `e48bf4fc3`.
`make rust-check` passed at `cf68bdc5d`. `make prep-pr` passed at
`45d5b5afe` with all 30 smoke tests. Review, exact-head CI and clean merged
replay are pending.

## 20:05Z check-in handoff

On `8a9e33a1c6d6038eac4c3288dc61e08d116cb9b2`, `rust-check` passed and `prep-pr` failed while linking the smoke build with `ld` signal 7. The workspace filled during the concurrent builds. The failed generated target was cleared. The published #3064 head `45d5b5afe` has all eight required CI checks green. Current `rust` `c9321c731` changes shared `exec.rs`, and the merge preview is clean. Merge current `rust` into the sync branch, run both gates in a clean target, then fast-forward the existing PR branch.

[Gate logs and additional receipts](handoff-evidence/)

## 20 December resync

[PR #3064](https://github.com/bitwisecook/tcl-lsp/pull/3064) is at `49c04866` with `rust` `fdeecbe762` merged. Both local gates passed, including 30 smoke tests. Fresh TclVM matched all 65 pinned comparisons on Tcl 8.4.20–9.1.0, and the CLI probe had no freshness warnings on the five profiles. [Exact gate and replay receipts](resume-49c04866/)

## Clean merged replay

#3064 merged at `618ac3d0f`. The clean replay passed on all five Tcl pins,
including 65 TclVM comparisons, the CLI layout and procedure markers,
and 26 focused CLI and VM tests. [Merged receipts](merged-618ac3d0f/) ·
[Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3009#issuecomment-7921711907)
