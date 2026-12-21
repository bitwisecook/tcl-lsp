# #2984 pinned try validation

The scope is C89 before P51. Chunk 13 forked `codex/2.2.8-13-2984` from
`3cc1251deedde14edd4d6719ba40f47940fcc28e`. Test commit `f780b0b83`
adapts the archived tests to current source and fixes the extra backslash
in the nested malformed literal fixture. It covers both TclVM compiler
paths and the standalone runtime.

Tcl 8.4.20 and 8.5.19 report `invalid command name "try"`. Tcl 8.6.18, 9.0.5
and 9.1.0 produce identical output on the validation and finally controls.
Malformed binding lists in `on` and `trap` produce `TCL VALUE LIST BRACE`,
including for a handler that cannot match. Neither the body nor `finally`
executes, even when `finally` would fail. On a valid handler, successful
`finally` preserves the body failure. Failing `finally` overrides it and
preserves the original error in `-during`.

For one clause, Tcl checks the completion code or trap pattern before
the variable list. An earlier malformed variable list wins over a later
invalid keyword, later malformed pattern or terminal `-`. A valid list
may have zero, one, two or three elements and only the first two are bound.
The 14 native runs exit 0 with empty stderr. [Replay](replay.txt)

Fresh TclVM `f780b0b83` reproduced the body side effect and subsequent
missing-variable error. Both product regressions failed before the patch.
TclVM `b7b258ab3` matches the native exit status, stdout and stderr for
the eleven release-availability, finally and reported-case comparisons. In
three additional validation-order comparisons, the ordering and sentinels
match. Four existing diagnostic error codes for handler keywords, completion
selectors, trap prefixes and terminal fallthrough still report `NONE`.
[Baseline](2984-vm-baseline.txt) · [Candidate](2984-vm-candidate.txt)

The TclVM control suite passed 112 tests after the plain test compiler gained
the procedure-body method. The standalone runtime `cmd_error::tests` suite
passed 13 tests. This is C89 candidate evidence. P51 measurement and clean
merge replay are still pending.

## P51 initial measurement

The benchmark compiles 30 ordinary or inline try commands 15 times per
process through an uncached procedure compile service. It verifies 30
release-compiled dispatches for the ordinary case and 90 beginCatch
instructions for the inline case. Start from the synced C89 head `a9218d5c3`.
The candidate `b445c073b` retains validated list elements through the generic
compile guard and local allocation. The inline emitter consumes the checked
binding plan directly. The strict Tcl paths now reach one registry invocation
and one split per handler variable list, down from two invocations and four
splits in each verified path.

Three alternating-order pairs for each mode and Tcl 8.6, 9.0 and 9.1 passed
all bytecode controls. All 36 processes exited 0 with empty stderr. In every
configuration the candidate was faster in at least one pair and slower in
another. Concurrent load rose from 4.9 to 7.0 against a four-CPU quota. The
wall-clock comparison does not establish a speed change. A review follow-up
at `432cb3ff6` retains Jim's lenient binding decoding and adds a guard test.
[Benchmark transcript](p51-initial-bench.txt) · [Workload](chunk13_try_compile.rs)

At `432cb3ff6` the registry typed-arm check, all 23 compiler control-flow
unit tests including Jim's binding-count guard, and all 112 TclVM control
cases passed. The final benchmark ran five interleaved pairs per release
and mode. The Tcl 9.1 ordinary workload's paired process-CPU median was
6.67% lower, and all five pairs were lower. Every other workload had
pairs in both directions. The ordinary medians were 15.71% higher in Tcl
8.6 and 21.18% higher in Tcl 9.0. Inline medians were 3.71% higher in 8.6,
1.60% lower in 9.0, and 3.46% lower in 9.1. Concurrent builds and the spread
across pairs limit the comparison. The reduction in parsing is structural.
[Final measurements](p51-final-bench.txt)

Run the pinned TclVM comparison from this directory.

```sh
python3 ../../3009/chunk13/replay.py C89 /path/to/tclvm --reference /path/to/reference-bin
```

This repeats all eleven scoped comparisons. `validation-order.tcl` preserves the separate baseline diagnostic-code differences for examination.

`make rust-check` passed at `432cb3ff6073aeec4f9ecd3a3f5f0b6fb80f2a39`.
The branch then merged current `rust` `e48bf4fc3` at `a7f7f7dda`
with no changes in the touched paths.

Fresh `tcl` and `tclvm` binaries at `a7f7f7dda` passed all five diagnostic
freshness probes and all eleven scoped runtime comparisons against the
pinned Tcl builds. This replay includes the final P51 change in the product.
[Fresh CLI probe](2984-final-fresh-probe.json) ·
[Final pinned replay](2984-final-pinned-replay.txt)

[PR #3067](https://github.com/bitwisecook/tcl-lsp/pull/3067) is open at
`9793f34919bcf5be6a2e034ef22203f18ea1a997`, synced to `rust` `8fd3a9191`.
`make prep-pr` passed at `a7f7f7dda` with all 30 smoke tests. Review,
exact-head CI and clean merged replay are pending.

## 20:05Z check-in handoff

The published #3067 head is `9793f34919bcf5be6a2e034ef22203f18ea1a997`. A merge preview against `rust` `c9321c731` finds a conflict in `runtime/rust/src/cmd_error.rs` and automatically merges `rust/tcl-vm/src/cmd_try.rs`. Reconcile #3050’s cancellation behavior with the handler validation changes, refresh both local gates, and rerun the eleven pinned comparisons and standalone compiled-try regression before updating the PR.

[Gate logs and additional receipts](handoff-evidence/)

## 20 December resync

[PR #3067](https://github.com/bitwisecook/tcl-lsp/pull/3067) is at
`827453cd3` with `rust` `fdeecbe762` merged. Both local gates passed,
including all 30 smoke tests. Fresh TclVM matched all eleven pinned C89
runs and all five CLI probes were fresh. The focused TclVM and
standalone suites passed 112 and 13 tests respectively. The original
five compiled cancellation fixtures and the eval control matched
stdout, stderr and exit status across the five pinned Tcl releases
in both runtimes, giving 60 of 60 comparisons. The merge uses the
existing compiled phase and cancellation paths and reuses the validated
handler variable lists in compiled admission.
[Exact-head evidence](resume-827453cd/)

To repeat the 60 comparisons, run this from the repository root of the
clean build of the merge. Set `AUDIT_DIR` to a checkout of the audit branch,
`TCL_REFERENCES` to the pinned `tclsh<major.minor>` directory, and
`MERGED_TCLVM` and `MERGED_STANDALONE` to the two freshly built binaries.

```sh
python3 "$AUDIT_DIR/notes/C89/chunk13/replay-compiled-controls.py" \
  "$TCL_REFERENCES" "$MERGED_TCLVM" "$MERGED_STANDALONE" \
  "$AUDIT_DIR/notes/3027/review/interp-cancel-eval-controls.tcl"
```

The runner takes the other five fixtures from the merged checkout and
compares exit status, standard output and standard error. Run the eleven
C89-specific comparisons separately with the command above.
