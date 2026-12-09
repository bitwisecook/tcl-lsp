# C180 — W105 never fires for bodies a hook handler walks

Owner: group 1 agent. User decision (2026-12-09): "fix C180 too, make proc bodies warn".
Worktree `/home/user/wt-c180`, branch stacked on the C140 branch (f7829366), target `/home/user/wt-c180/target`.

## Before

[hooks-before.txt](hooks-before.txt) (C140 head): W105 only for `uplevel 1` and `interp eval {}` (lines 9, 10, 17, 18).
Oracle ([fix/compare.txt](fix/compare.txt), `orig` rows): `catch "set r $x"`, `foreach i {1} "set r $x"`, `namespace eval ns "set r $x"` and `proc p {} "set r $x"` with `x = {[set ::pwned 1]}` all run the injected command (`pwned=1`) on 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.
New test `w105_reaches_bodies_owned_by_hook_handlers` failed (`left: []`), and the C140 substitution test with the hook families added failed (`left: [1..7, 11, 12, 17]`).

## Cause

W105 was emitted from the generic body walk (`dispatch_body_arguments` / `dispatch_concatenated_script`), which a command whose analyser hook owns its body walk (proc, optproc, oo::define, namespace eval, foreach, switch, catch, apply) never reaches; C140 copied that skip for `[...]` for parity.

## Fix

- One owner: `emit_w105_at_body_roles` emits W105 at every `ArgRole::Body` position of the resolved head (namespace-import fallback kept; only the first word of a concatenating script), called from `process_command` before the hook dispatch and from `dispatch_nested_segment`. The generic walk's two W105 calls, `hook_owns_body_walk`, and the now-unused `WordFacts.fragments` and walk parameters are removed.
- Brace fix only where it keeps meaning: offered when the body is substitution-free or runs in its own frame at once (`CommandRegistry::plain_body_arg_indices`, i.e. `BodyKind::Plain`). A substituting `Structural` body (`proc`, `namespace eval`, `after`, `bind`, …) and `uplevel` get the diagnostic without the edit. First rewrite run with the fix everywhere showed why: braced `proc` failed `can't read "x"` on every release, braced `namespace eval` failed on 9.0/9.1 (kept in the record below).

## After

[hooks-after.txt](hooks-after.txt): W105 on every family at top level and in `[...]` (lines 2–6, 8–18); line 7 `apply [list {} "puts $x"]` stays exempt (whole-word command substitution).

## Rewrite check

LSP `Wrap code block` applied until NOT_OFFERED ([fix/apply-*.txt](fix), [fix/applied.tcl](fix/applied.tcl)): `catch` and `foreach` braced; `namespace eval` and `proc` not offered.
[fix/compare.txt](fix/compare.txt): applied `catch pwned=0|foreach pwned=0|nseval pwned=1|proc … pwned=1`, exit 0, empty stderr on all five releases — the braced bodies no longer run the injection (intended BehaviourHardening); the unfixable ones are unchanged.
Earlier run with the fix offered for every body (before the same-frame gate): applied `proc rc=1 msg=can't read "x"` on all releases, and 9.0/9.1 exit 1 on `namespace eval ns {set r $x}` (`can't read "x"`).

## Tests

tcl-compiler: `w105_reaches_bodies_owned_by_hook_handlers`, `w105_brace_fix_only_where_the_body_runs_in_its_own_frame`, updated `w105_reaches_bodies_written_inside_a_command_substitution`. tcl-lsp-server e2e: `w105_reaches_hook_owned_bodies`.

## Codex P2 (#2889 r4853918430): unbalanced literal brace

`proc p {} "return }"` was offered `{return }}`. Fix 126cf784: the fix text is
checked with `tcl_syntax::list::brace_quotable` (TclScanElement port); text that
would need backslash quoting gets W105 without an edit. Red first
(`left: true`), then green: `cargo test -p tcl-syntax --lib brace_quotable`,
`cargo test -p tcl-compiler --lib w105` (15 passed), full tcl-syntax,
tcl-compiler and tcl-lsp-server suites, `cargo xtask value-transfers`,
`make rust-check`: all ok.
