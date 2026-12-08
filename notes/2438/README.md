# #2438 — W230/W232 when the container is a command substitution

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Research on the same fresh binary as notes/2387.

## Reproduction

`w2438.tcl`: no diagnostics; expected W230 at 1:21 and 2:27 and W232 at 3:34. Controls `w2438_controls.tcl`: 1:16 W230,
3:11 W230, 5:17 W232. `w2438_more.tcl` silent on every line. Every line prints empty on tclsh 8.4.20–9.1.0.
`w2438_shadow_control.tcl`: a shadowing `proc list` suppresses the assigned form (W113 only), as it should.

## Cause and plan

The written-word check reads only literal containers; the proven re-run never records a `[…]` word (`proven.rs`
`may_be_proven` rejects `[`; `proven_substitution` returns None for `Part::Command`); and nothing publishes the
operand's value. Plan: a sibling of `proven_word_value` that folds a whole-word command substitution through
`LatticeDriver::fold_cmd_subst` (routes only) at the statement's uses minus `written_before`, built with the same setup
as the per-unit lattice. Line 3 also needs the `string repeat` route (#2437 family). Shares the proven-value owner with
#2387 cause 1.

2026-12-08: an opus subagent drafts the change edit-only on `claude/group10-2438` (branched from the #2387
commit dd53ad47); not built yet.
