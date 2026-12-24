# Soundness review of claude/2.2.8-04-3308 (#3308, #3310, #3312, #3334, #3302)

**Verdict.** Every repro in the five issues is fixed. No defect below was introduced by the diff in general use, but #3302, #3312 and #3308 are only partly fixed. Separately, uplevel inlining, a pre-existing fault in one of the files you touched, corrupts source text.

**Binary and branch.**
- The branch moved while I worked: 381ba6335 (#3339), then merge ade6afb91.
- Your binary was rebuilt at 18:29. Early runs used the 18:09 build. From the `/tmp/claude-0/s/020801056972/scratchpad/review3308/new` copy onwards I used the 18:29 build, which reports `g381ba633`.
- I did not review 381ba6335 or the merge.

"All" means I reproduced it on 8.4, 8.5, 8.6, 9.0 and 9.1. "Base too" means the `tcl-base` rewrite also misbehaves. Everything was run with `--profile full`. Line numbers are at the current head.

## A. Severe, pre-existing

**A1. Uplevel inlining applies edits at the wrong file offsets and destroys source.** All; base too.
```tcl
proc P {body} {uplevel 1 $body}
proc q {} {P {set k 1; puts $k}}
q
```
- Output becomes `proc P {body} 1plevel 1 $body}`.
- Expected `1`; got `can't read "body": no such variable`.
- `P {if {1} {puts hi}}` turns `proc` into `pro1P`.
- Cause: `inline_uplevel.rs:684` `lower_literal_script` (called at :595) lowers the literal as if it began at offset 0. The spliced statements then carry body-relative spans that later passes treat as file offsets.
- Fix: lower at the argument token's content offset, or decline the inline.

**A2. The static form writes one caller's constants into the shared helper.** All; base too.
```tcl
proc show {} {uplevel 1 {puts $k}}
proc q {} {set k 1; show}
proc r {} {set k 2; show}
q; r
```
- `show` becomes `{uplevel 1 {puts 1}}`. Expected `1 2`; got `1 1`.
- An `if {$k > 3} …` body is emptied entirely: expected `small big`, got nothing.
- Cause: `inline_uplevel.rs:563` clones the callee body, spans included, into each caller.
- Fix: spliced statements must not be rewritable. Give them empty or synthetic spans, or have the passes skip `Block`s from this inliner.

## B. Issue fixes that are incomplete

**B1. #3302: O122 (and partly O121) still changes behaviour.** Base too in every case. The rows marked "all" ran on five releases; the others on 8.6 only. Recursive step is `return [f [expr {$n-1}]]`.

| # | Body before the recursive step | Expected | Got | Releases | O121 too |
|---|---|---|---|---|---|
| a | `if {$n == 0} {return -code break}`, called as `foreach i {1 2} {f 2; puts $i}` | error `invoked "break" outside of a loop` | loop silently ends | all | yes |
| a2 | `if {$n == 0} {return -code return x}`, caller `proc g {} {f 2; return after}` | `after` | `x` | 8.6 | yes |
| a3 | `return -level 2 boom` | caller continues (`z`) | `boom` | 8.6 | not tested |
| b | `proc h {} {return [info level]}`; `if {$n == 0} {return [h]}`; `f 3` | `5` | `2` | all | yes |
| c | `if {$n == 2} {global k}; set k $n; if {$n == 0} {return x}`; global `k` is 0; `f 2` | `k` = 2 | `k` = 0 | all | no |
| d | `if {$n == 0} {return [subst {$k}]}; set k 1` | error `can't read "k"` | `1` | all | no |
| e | `proc h {} {return -code break}`; `if {$n == 1} {h}; if {$n == 0} {return x}` | error | empty result, no error | all | not tested |
| e2 | `if {$n == 1} {::break}` | error | empty result, no error | 8.6 | no |
| f | `lsort -command cmp {b a}` where `cmp` upvars `k` | `b a` | `a b` | all | no |
| g | helper reached through `interp alias {} hh {} h`, where `h` upvars `k` | `0` | `1` | all | no |
| h | `trace add variable n write tr` | `tr` never fires | fires 6 times | 8.6 | no |

- More forms of c: `f 3` in the same program raises `variable "k" already exists`. `variable v` and `namespace upvar` under a condition also corrupt the namespace variable (8.6).
- More forms of d: `expr \$k+1` behaves the same way (8.6).
- h also breaks `trace info variable k`, which accumulates entries.
- O121 only: `proc h {} {upvar 2 n x …}` gives `none` instead of `1`. An unset trace on a local fires before the callee instead of after (8.6).
- Minor: `foreach v [list [info exists v]] …` gives `0 1 1` instead of `0 0 0`. `loop_only_variables` counts the loop's own list word as inside the loop.

Fixes, in `tail_call.rs`:
- **a, e:** decline both O121 and O122 when the body has a `return` with options. `body_has_loop_escape` ignores returns altogether.
- **e2:** use the resolved command and `Traits::BREAKS_LOOP | CONTINUES_LOOP`, or `invocation_completion`. The names `break`/`continue` are hard-coded in `one_frame_serves_every_call` (:299) and in `inline_uplevel::statement_has_completion_escape`.
- **b:** `frame_readers` (:310) only sees upvar/uplevel-style reach. It must also count callees whose body is itself frame-reaching (`command_reaches_frame`, so `info level`). O121 at :99 never consults callees and should.
- **f, g:** match a callee name appearing in any word, and decline when aliases are created.
- **c:** `surely_writes` (:390) treats `set k` as defining a fresh local. Decline unless every scope alias dominates the whole body.
- **d:** treat computed or braced `subst`/`expr` text as reading every local.
- **h:** decline on `trace`.
- `frame_readers` also uses the default-registry wrapper, not `ctx.registry`. `collect_upvar_targets_with_registry` exists.

**B2. #3312: a quoted condition still loses its body.** All; base too.
```tcl
proc p {} { set b 1; foreach i {1 2} { if "$b == 2" break; puts $i } }
p
```
- Becomes `if 0 ; puts $i`. Expected `1 2`; got `wrong # args: no script following "0" argument`.
- `elseif "$b == 2" continue` fails the same way (8.6, 9.1).
- Cause: `elimination.rs:1071`. After whitespace is trimmed, the previous word's closing `"` passes for an opening one. The same test makes a bare body on its own line in a `switch` list vanish (`2\n break` loses a list element). I saw the text deleted, but only in already-dead code, so no behaviour change.
- Fix: do not infer this from preceding characters. Use the IR body span to tell whether the span is a whole word. At minimum, accept `{`, `[` and `"` only when no whitespace was trimmed.

**B3. O107 now writes `{}` for a dead condition.** 8.4 only; clean on 8.5 and 8.6.
```tcl
proc p {} { return ok; while {[incr w] < 3} { puts x } }
puts [catch p m]$m
```
- Becomes `while {} {  }`. Expected `0ok`; got `1syntax error in expression "": premature end of expression`. 8.4 compiles it eagerly.
- Base also fails this program. **Partial regression:** in one generated program base was right and the head is wrong: a dead `while` in a `for` in a `foreach`, after an unset-variable read (seed 13, `r1.out`).
- Fix: in `emit_unreachable`, never report a span that is a condition word, or write `0`.

**B4. #3308: a `try` body's result is read by `on ok {r}`.** 8.6 and later; base too.
```tcl
proc p {} {
 try {
  set n 2
  if {$n > 5} {puts x}
 } on ok {r} {puts <$r>}
 return q
}
puts [p]
```
- Expected `<>`; got `<2>`.
- Fix: `structure_elimination.rs:262` should pass `position.gives_result || handlers bind a result variable`.
- The same gap in O126: `try {puts a; set n 2} on ok {r} {puts <$r>}` deletes the `set`. Expected `<2>`; got `<>` (8.6, 9.1). `contributes_to_result` (`elimination.rs:967`) only knows the procedure's final command. `catch {…} r` is handled correctly.

**B5. #3334: trimming eats an escaped trailing space.** All; base too.
```tcl
if {1} {puts a\ }
puts b
```
- Becomes `puts a\⏎puts b`, giving `wrong # args`. Expected `a ` then `b`.
- Fix: `helpers/tokens.rs:212`, keep one whitespace character after an odd run of backslashes.

## C. Outside the diff, seen in passing

- **O100 gives an unset variable a later value** (`propagation.rs:2049`). `proc f {p} {if {$p <= 0} {return $b}; set b 5; puts x}`, then `f 0`: expected `can't read "b"`, got `5` (8.4, 8.6; base too). When the last line is a self-call, base was right only because it did O122 instead.
- **O126 deletes a store read by a deeper recursion** through `uplevel 1 {info exists k}`. Expected `1`, got `0` (8.6; base too).
- **O125 sinks a store past a computed `$c 1 {… info exists k}`** in a `dict for` body (8.6; base too).
- **Unbounded recursion now loops forever** instead of raising `too many nested evaluations`. #3302 already calls this possibly acceptable.

## D. Lost rewrites and tidiness

- **O122 lost where it was valid:** any body using a `catch {…} msg` variable, `regexp` captures read only after a match, or `lassign` locals. On 8.6+ these fall back to `tailcall`; on 8.4 and 8.5 nothing fires. `surely_writes` could accept a catch result variable and `lassign`.
- **O112 leaves `if {0} {}`** at the end of a procedure even when the previous result is empty (`puts $x; if {0} {puts never}`), and at top level, where nothing normally reads the result. Safe but noisy.
- **O122 still fires on ordinary code:** gcd, factorial with accumulator, list reverse, countdown, walk with a helper, switch-based, foreach locals.
- **Duplication:** `structure_elimination.rs` repeats the `::when::` test that `elimination::procedure_result_span` already holds.
- **Comments that overclaim:** the O122 module doc ("no command asks about or reaches its frame") is false given B1 b, f and g. `starts_a_command`'s doc does not match its test (B2).

## Tested clean

- **Hand cases:** about 250.
  - Results of nested, taken and dead `if`/`switch`/`while`/`for`, `lmap`, `catch`, `eval`, `apply`, `namespace eval`, TclOO methods.
  - 26 dead-store chain forms.
  - 38 body-extraction forms: comments, quoted bodies, multi-line strings, switch lists, continuations. Only B5 failed.
  - `return`/`break`/computed commands inside inlined uplevel bodies.
- **Random:** about 245 generated files of 14 procedures each (about 3,400 procedures), four to five one-minute runs, releases rotating over 8.4, 8.5, 8.6 and 9.1. Once variables were initialised and 8.4 was dropped, the last two runs (95 files) showed no difference. Earlier differences were B3, O100 above, and reads of unset variables or wording changes from O110, which you excluded.
- **No panics or tool failures.** Programs that hit the 10-second limit were skipped, not compared.

Scripts and outputs are in `/tmp/claude-0/s/020801056972/scratchpad/review3308` (`run.py`, `gen.py`, `gen2.py`, `m.tcl` for the five-release matrix, `d.tcl` for recursion). Nothing in the repo was changed.

**Suggested order:** A1, A2, B2, B1 a–c, B4, then the rest.
