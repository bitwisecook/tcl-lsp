# C140 — W105 absent for a body written inside `[...]`

Owner: group 1 agent. Branch `claude/sleepy-carson-szmspg` restarted from origin/rust a44291bb (its #2794 squash-merged as e12a99ba). `source scripts/dev/agent-build-env.sh` (target `/home/user/tcl-lsp/target`).

## Before (fresh binary at a44291bb)

`python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed sub.tcl` — binary mtime 23:11:36Z, fresh.
`eval "puts $x"` at top level: W101 + W105. `set s [eval "puts $x"]`, `set r [eval +$x]`, `puts [catch "puts $x"]`: W101 only.
[sub-before.txt](sub-before.txt), [top-before.txt](top-before.txt) were re-run with the same binary after the source edit (so they print STALE); the W105 rows match the fresh run above.

## Cause

`Analyser::run_nested_command_diagnostics` collects every command inside a `[...]` and runs `dispatch_nested_segment`, which runs the dispatch-site checks but never W105. W105 is only emitted from `dispatch_body_arguments` (the top-level generic body walk), which a substitution never reaches.

## Fix

- `dispatch_nested_segment` calls a new `emit_substitution_w105`: the surface's `ArgRole::Body` indices (only the first of a `SCRIPT_CONCATENATES_ARGS` script, via the extracted `script_concatenates` shared with `dispatch_body_arguments`), with the word fragments for the fix span.
- Skipped where top level skips: definition handlers (`definition_handler_owns_body`) and hooks whose handler keeps an unbraced body from the generic walk (`hook_owns_body_walk`: proc, optproc, oo::define, namespace eval, foreach, switch, catch, apply). `uplevel` and `interp eval` hand an unbraced body back to the generic walk at top level, so they are checked nested too.
- `w105_brace_wrap` takes a quoted body's text from the source: a nested segment's word text is normalised (`$x` → `${x}`).

## After

[sub-after.txt](sub-after.txt), [top-after.txt](top-after.txt), [hooks-after.txt](hooks-after.txt) (fresh). In hooks.tcl top level and `[...]` now agree line for line: W105 for `uplevel 1` and `interp eval {}` only (lines 9, 10, 17, 18). The remaining families never emit W105 → C180.

## Rewrite check

`tcl_probe.py lsp code-action fix/orig.tcl --require-fresh --at '"set r $x"' --select --apply 'Wrap code block'` → `set s [eval {set r $x}]` ([fix/apply.txt](fix/apply.txt), [fix/applied.tcl](fix/applied.tcl)).
[fix/compare.txt](fix/compare.txt), pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0: original `s=1 pwned=1`, fixed `s=[set pwned 1] pwned=0`, exit 0 and empty stderr on both. The difference is the intended BehaviourHardening (the injected `[set pwned 1]` no longer runs).

## Tests

- `w105_reaches_bodies_written_inside_a_command_substitution`, `w105_fix_inside_a_command_substitution_wraps_the_body_word` (tcl-compiler) — failed before the fix (`left: [13]`; fix produced `{puts ${x}}`), pass after.
- e2e `w105_reaches_a_body_inside_a_command_substitution` (tcl-lsp-server).
