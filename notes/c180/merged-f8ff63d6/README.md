# C180: replay on clean `rust` `f8ff63d6`

C180 was fixed by the shared W105 emitter in PR #2889, merged at `d9257190`. This replay uses a clean debug build of `f8ff63d6` with `--require-fresh`.

- **`hooks.tcl`:** W105 fires on lines 2–6 and 8–18 in both the CLI and settled LSP. That covers proc, namespace eval, foreach, switch, catch, oo::define, uplevel and interp eval, at top level and inside `[...]`. W301 also fires on the two `uplevel` lines.
- **Line 7:** `apply [list {} "puts $x"]` stays exempt, as the #2889 evidence records, because the argument is a whole-word command substitution.

This matches `../hooks-after.txt`. Verified complete.
