Refs #3073 (C258).

Tcl rejects repeated evaluation attempts after an idle interpreter receives `interp cancel -unwind`. The two runtimes now clear an unwind at the completion of an evaluation that actually started. An evaluation rejected at entry leaves the unwind in force. TclVM checks cancellation before dispatching a resolved hidden command.

The three shared file and stdin fixtures cover the validator's idle and result-word cases, valid hidden commands, and the existing reset when an ancestor evaluates. The plain request still applies once, and an unwind of a running evaluation clears on exit.

[Fail-first controls and fresh comparison](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/3073)

## Current verification

Both local gates passed on `31925b516`, including all 30 smoke tests and agreement on all 393 command backings. Published head `6e3ebdce0` contains `rust` `db753102c`.

The full touched workspace and standalone suites passed. Fresh TclVM and standalone match all 30 pinned stdout, stderr and status comparisons against the five manifest-pinned Tcl releases. The freshness-checked CLI probe ran on the issue control.

The original and review controls add 100 exact comparisons and preserve all 20 recorded legacy refusals.
