Review of claude/2.2.8-04-3308. I read the repo only and ran no cargo or make. I found 10 miscompiles that still reproduce at the head. In three of them (#2, #9, #10) at least one program that the base got right is now wrong. I also found one large over-decline that switches O121/O122 off in most real files.

**Check the gate first.** From about 19:22 to 19:35 UTC the root disk was 100% full (about 1 MB free). At that point I saw no cargo process near the top of `ps`. The disk later went to 31 GB free, and `wt-3308/target` was rewritten at 19:31. I cleared nothing. Treat any gate result from that window as suspect (AGENTS.md says the same about ENOSPC) and rerun it.

Unless noted, each case was run on 8.5, 8.6 and 9.1. "Base" is `tcl-base`. Case files and outputs are in `/tmp/claude-0/s/020801056972/scratchpad/review3308b/`.

## A. Defects reproduced at the head

**1. O112 leaves a trailing backslash-newline, which breaks the braces (#3339 family). Base is also wrong.**
```tcl
proc f {} {if {1} {puts a \
}}
f
```
- Expected `a`. The output is `proc f {} {puts a \}`, which fails with `missing close-brace`.
- With `; puts b` after the `if`, the text becomes `puts a \; puts b`. With a command on the next line, that command is joined on as arguments.
- The same happens for a kept `else` body, a `switch` arm and a `for` init.
- Run on 8.4, 8.6 and 9.0.
- Location: `reindented_body` in `optimiser/helpers/tokens.rs` (read, matches the output). The new code after `trim_end_matches` handles an odd backslash followed by space, tab or CR, but not by `\n`. The trim removes the newline and keeps the `\`.

**2. O109 deletes a `for` init that the condition still reads. This is very ordinary code. Base is also wrong on most forms.**
```tcl
proc f {c} {for {set z 0} {$z < 2} {incr z} { puts $c; break }; return}
f 3
```
- Expected `3`. The output is `for {} {$z < 2} {} {...}`, which fails with `can't read "z": no such variable`.
- It happens when the first iteration always leaves (`break`, `return` or `error`) and the init is constant. It also happens at top level and in a TclOO method.
- It is newly wrong where O122 used to rewrite the whole proc and is now declined. Example: the same loop with `return $c`, then `f 2`, in a file that contains `proc rep {b} {uplevel 1 $b}`.
- `set z 0; for {} {$z < 2} ...` is right, because O101 folds the condition there.
- Location not confirmed. It is one of the two O109 emitters: `emit_dead_stores_and_unused`, or `couple_const_dead_store_chain`.

**3. O122: a call that returns before a top-level `global` or `variable` writes the global instead of its own local. Base is also wrong.**
```tcl
set x G
proc f {n} {if {$n == 0} {set x 5; return $x}; global x; return [f [expr {$n-1}]]}
puts [f 2],$x
```
- Expected `5,G`, got `5,5`. Also wrong on 8.4. `variable x` in a namespace fails the same way.
- Location: `links_a_variable_on_some_path` in `tail_call.rs` (read). It counts only links nested below the body's top level. A top-level link is also skipped by any earlier `return`, or by a tail site in an earlier `if`.
- The doc comment ("a call that skips it has a local of that name") claims more than the code checks.

**4. O122: a read inside `[catch {...}]` or `[try {...}]` is not seen. Base is also wrong.**
```tcl
proc f {n} {if {$n == 0} {return [catch {puts $z}]}; set z 1; f [expr {$n-1}]}
puts [f 3]
```
- Expected `1`, got `1` then `0`.
- Also wrong: `[catch {expr {$z}}]` in a `return` or an `if` condition; `[catch {if {$z} {}}]`; `[catch {while {$z > 5} {}}]`; `[catch {foreach a $z {}}]`; `[try {expr {$z}} on error {} {...}]` (8.6 and 9.1).
- Right: `catch` as a statement, `[catch {set y $z}]`, `[info exists z]`.
- Location: `reads_an_earlier_local` in `tail_call.rs`. It relies on def-use chains plus `collect_rmw_hidden_reads`, and neither appears to record these reads. I inferred this and did not trace it.

**5. O121 and O122: abbreviated `info` subcommands are not recognised. Base is also wrong.**
```tcl
proc f {n} {if {$n == 0} {return [info lev]}; f [expr {$n-1}]}
puts [f 3]
```
- Expected `4`, got `1`.
- Also wrong: `info fr`, `info loc`, `info var`, and a helper `proc lv {} {info lev}`. O121 is wrong with `info leve`.
- The full names are handled, and so were the abbreviated `trace add var`, `namespace upv`, `dict app` and `array si`.
- Location: probably `registry.invocation_traits` / `command_reaches_frame` not resolving a unique prefix. Not confirmed.

**6. O121 and O122 ignore an execution trace on the procedure. Base is also wrong.**
```tcl
proc w args {puts enter}
proc f {n} {if {$n == 0} {return z}; return [f [expr {$n-1}]]}
trace add execution f enter w
f 2
```
- Expected `enter` three times, got it once. With a `leave` trace and O121, the order changes from `z leave leave leave` to `leave leave z leave`.
- Location: `procedures_needing_their_frames` (read). It looks at variable traces inside bodies, but not at `cu.ir_module.traced_commands`, which already exists.

**7. O122 writes parameter names without quoting. Base is also wrong.**
```tcl
proc f {{{a b}} n} {if {$n == 0} {return ${a b}}; f 1 [expr {$n-1}]}
puts [f 9 2]
```
- Expected `1`, got the error `can't use empty string as operand of "-"`. The output has `lassign [list ...] a b n`.
- Location: `make_reassignment` (read). This is rare.

**8. O125 (outside your list) sinks a store whose value can raise. Base is also wrong.**
```tcl
proc f {a c} {set b [expr {1/$a}]; if {$c} {puts $b}; return ok}
puts [f 0 0]
```
- Expected a divide-by-zero error, got `ok`.

**9. The known #3368 now reaches programs the base got right.**
```tcl
package require Tcl
proc f {p} {puts p$p; if {$p <= 0} {return done}; set p 1; return [f [expr {$p-1}]]}
puts [f 3]
```
- Expected `p3 p0 done`, got `p3 p2 p1 p0 done`.
- O122 used to rewrite the whole proc. It is now filtered out, so the wrong O109 is what remains. `info level` in the body, or a dynamic `uplevel` in the file, has the same effect.
- So #3368 needs to land with this branch or before it.

**10. O110 (outside your list) drops a read that would raise. The base was right on both programs because it made a different rewrite.**
- `set a [expr {(($a > $c) && 0)}]` with `a` unset becomes `set a 0`, and the error is lost.
- Found by the generator in two programs, 8.6 and 9.1. Both now get O121 where the base differed.

## B. Rewrites needlessly lost (the base made them and was right)

**B1, the most important. One dynamic construct anywhere in the file turns off every O121 and O122 in it.**
- `package require Tcl` as the first line is enough. Plain gcd, factorial and countdown then get nothing.
- These do it too:
  - `source` (even inside `if {0}`), `eval $s`, `$cmd a`, `{*}$s`
  - any `uplevel $body` helper, `foreach x {a b} {proc $x ...}`, `rename $o yy`
  - `namespace eval q $b`, `apply $l`, `interp create` with `i eval`, `namespace import m::*`
- Cause (read): `procedures_needing_their_frames` calls `!cu.command_mutations.trusts_proc_binding(word)` for every word of every body. That function returns false for all names once `dynamic` is set.
- Suggestion: use a check that ignores the module-wide `dynamic` flag, such as the `observed_proc_binding` it wraps. The cost is that a helper rebound dynamically to something that reaches the frame would be missed. Those cases need deciding on their own evidence, for example a computed command in the body itself.
- `package provide`, `interp alias`, a literal `rename`, `after`, `subst`, TclOO classes, variable traces, and `if`/`catch` with a dynamic body do not trigger it.

**B2. `return -code error "bad n"` as an argument guard loses both O121 and O122.** The `Return` test with `words.len() > 1` treats every option alike. The message and code are the same after a loop or `tailcall`; only `errorInfo` differs. `-code break` and `-code return` do need the decline. `-code ok` does not.

**B3. `namespace import ::m::f` of the recursive procedure itself loses O122.**

**B4. The word match uses plain text.** A parameter or variable that shares its name with an `upvar` helper turns the rewrite off (`proc n {v} {upvar ...}` alongside `proc f {n}`).

**B5. `body.contains("\\$")` drops O122 to O121 for any `\$`**, such as `regsub {a\$} ...` or `"cost \$$t"`.

**B6. O122 drops to O121 when a local is set by `lassign`, a successful `regexp`, or `[catch {...} m]`.** Examples: `set l [lassign $l x]`, `if {![regexp ... -> inner]} {return ...}`. This is conservative and right, but common in list walking. `lassign` and the `catch` result variable always write, so `surely_writes` could accept them.

**B7. `proc f "n {acc x}" {...}` (quoted parameter list) loses O122.** This is minor.

## C. Comments and code quality
- `CoupleCtx::result_spans` (manager.rs:563) still says "The final command, whose result is the function's". It now also holds `try` body ends.
- `extract_body_text`'s numbered steps still say step 4 strips all trailing whitespace. The escaped-space exception is not mentioned, and the newline case is defect 1.
- The tail_call.rs module header says "no command asks about or reaches its frame". Defects 4, 5 and 6 break that.
- I found no dead code in the diff.

## D. What was right
I ran 405 hand-written cases, most on 8.6 plus one or more other releases. 360 matched and 45 failed; every failure belongs to section A.
- **uplevel inlining, 34 of 34 right:** shared bodies, line continuations, UTF-8, nesting, `break`/`return` escapes, namespaces.
- **O107, O112 and `try`/`catch` results, 80 of 81 right:** bare bodies, dead conditions, `switch` fall-through, comment tails, `on ok {r}` forms, `lmap`, `dict map`. The one failure is defect 1.
- **Ordinary code, 33 of 33 right:** still O122 for factorial, gcd, list walk and search when the file has no dynamic construct. O107 on dead code and dead stores near `try` match the base, apart from the `try` result fix.
- **Frame-sensitive callees all right:** alias, rename, ensemble, method, lambda, math function, `unknown`, variable-trace and execution-trace callbacks.
- **Random programs:** gen2 ran 33 files with 2 failures (both defect 10). gen3, my extension with uplevel, `try` and links, ran 326 files with 11 minimised failures:
  - 4 are #3361
  - 3 are #3368 (defect 9)
  - 2 are defect 2
  - 2 are the O125 fault (defect 8)
  - About 13 other gen3 files differed as a whole but not once split into single procedures. I did not look into them.

## E. Suspicions, not reproduced
- `result_spans_of` covers `try` only. The `catch {...} r` forms I tried were right, but nothing in that function protects them.
- `bare_body_starts` can also record a statement's own start when a body has no word of its own. A dead command would then be replaced by `{}` instead of being deleted. That would be harmless in dead code but ugly.