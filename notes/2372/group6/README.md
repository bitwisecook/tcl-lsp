# #2372, group 6: the W210 note promised narrowing the analyser does not do

Witnesses `v0`–`v4` guard `puts $x` (after `if {$c} { set x 1 }`) with the idioms the W210 KCS note listed as
existence checks: `[info vars x] ne ""`, `[llength [info vars x]]`, `[lsearch [info vars] x] > -1`,
`[info locals x] ne ""`, `![catch {set _ $x}]`. `v5` is the `[info exists x]` control.

`oracle.txt`: every witness prints `1` and exits 0 on 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0
(`p 1; p 0`, so the guarded read runs once and is skipped once).

`base-cli.txt` (`tcl diag --json`, base binary 79857da2, 1-based): W210 on `v0`–`v4` at the guarded `puts $x`,
tcl8.6 and tcl9.0; `v5` clean.

Owner: the registry declares which invocation denotes an existence query (`docs/design/compiler/sccp-core-analyses.md`);
only `IntrinsicId::InfoExists` and `ArrayExists` exist, and `existence_query::in_text` reads only those. There is no
`info vars` / `info locals` existence intrinsic, so recognising the idioms is a registry feature, not a condition
transfer fix. The issue offers two resolutions; group 6 took the first: the KCS note loses the promise.

Branch `claude/group6-2372` (base rust f427bca5), commit 9683fc90: docs only (`docs/kcs/codes/kcs-diagnostic-w210-variable-read-before-set.md`).
