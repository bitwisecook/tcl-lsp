# Validation of PR #3107 (issue #1655), BASE rust 7007366c vs MERGED rust 1523225e

Verdict: PARTIAL. Both abstention limits are lifted and the corpus shows no regression or slowdown. Four findings, none already in #3202.

Method. Fixture is the PR's COMPUTED_METACLASS (mkdialect creating `::T::D::class`), then a prefix snippet, then
`::T::mkdialect ::T::D`, then `::T::D::class create ::T::W {method go {} {return went}}` and `puts [[::T::W new] go]`.
"Accepted" means the factory was proved to be reached: `tcl diag --dialect tcl8.6` reports no W307/W308 and LSP definition finds `go`.
Generator: `gen.py` and `run.sh` in this directory. Case files are in `cases/NAME.tcl`.
tclsh 8.6 and 9.1 agree in every row below.
Diag counts below are `diagnostics=N` from the CLI. A count of 0 or 1 with only an unrelated hint means accepted. A count of 2 or more means abstained.

## 1. Issue acceptance: PASS
- Limit 1 (conditional return in the prefix proc), `cases/c1_condret.tcl`:
  `proc ::T::prefix {name} {if {[info commands $name] ne {}} return; set after 1}`, called as `::T::prefix ::T::known`.
  tclsh: `went`. BASE=3 diagnostics (abstained). MERGED=1 (an unrelated W211 hint), factory proved.
  LSP `definition` on `go` (`nav_c1_condret/a.tcl`, 0-based line 19, col 20): BASE has 0 locations, MERGED has 1 (`a.tcl 18:36-18:38`).
- Limit 2 (`eval $ninja` with a default), `cases/c2_evaldef.tcl`:
  `proc ::T::prefix {{ninja {}}} {eval $ninja}`, called as `::T::prefix`.
  tclsh: `went`. BASE=3 diagnostics. MERGED=1 (an unrelated W101 warning), `go` resolves.
- Error-bearing controls stay rejected, identical in BASE and MERGED:
  - `return -code error`, `return -code break`, `return -code continue`, `return -code 7`, `return -code return`
  - `eval {error stop}`, `eval {break}`, `eval {continue}`
  - `eval` of a `[list error stop]` or `$e stop` argument
  - `eval` with a wrong-arity `::T::foo`
  - an unbalanced or unknown script
  - `eval` without its argument
  - `eval` with `{*}{error stop}`
  - infinite `while {1} {}` (tclsh hangs)
- These errors are all rejected by both. No other rejected control I tried was accepted by MERGED, apart from the false acceptances listed below.
- The prefix-proc matrix passes: error in if/else branches, while+break, foreach+error, return inside a loop, uplevel, tailcall, catch, redefinition (before and after the call), and rename of the prefix proc. In the redefinition and rename rows MERGED matches tclsh.
- Improvement over BASE: MERGED now rejects `if {[error stop]} {}`, `expr {[error stop]}`, `set x [error stop]` and `string map {a b} [error stop]` in the prefix proc. BASE falsely accepted these.

## 2. Findings

### F1. `{*}` argument to `apply` — regression introduced by this PR, already in #3202 (confirmed)
`cases/e_expand_apply.tcl` prefix: `proc ::T::prefix {} {apply {{required} {return done}} {*}{}}`, then `::T::prefix`.
- tclsh 8.6 and 9.1: `wrong # args: should be "apply lambdaExpr ..."`. The factory is never reached.
- BASE: 2 diagnostics (rejected). MERGED: 0 diagnostics (falsely accepted).
- Command: `merged-3107/tcl diag --dialect tcl8.6 cases/e_expand_apply.tcl`.
- Severity: regression introduced by the PR. It is a P2 already tracked in #3202.

### F2. Namespace-existence abstention — regression versus BASE, already in #3202 (confirmed)
- `cases/h_apply_T.tcl`: `proc ::T::helper {} {return done}`, `proc ::T::prefix {} {apply {{} {set q [helper]} ::T}}`, then `::T::prefix`.
  tclsh: `went`. BASE=1 diagnostic (accepted). MERGED=3 (abstained).
- `cases/h_inscope_T.tcl`: `namespace inscope ::T {set q [helper]}`. tclsh: `went`. BASE=0 (accepted). MERGED=2 (abstained).
- The same change correctly turns a BASE false acceptance into a rejection: `apply {{} {set q 1} ::Missing}` (`cases/h_apply_missing.tcl`) gives BASE=1, MERGED=3, and tclsh says `namespace "::Missing" not found`.
- Severity: a real loss of navigation that BASE had (false negative), in exchange for soundness. Already described in #3202 ("Gap" section); the five `false` rows in the PR test are this.

### F3. A command defined later or only in an uncalled proc counts as present inside loop and eval bodies (NEW)
Callee names in `foreach`/`eval` bodies seem to be resolved against procs anywhere in the file, not procs defined by that point. Repros:
- `cases/h_helper_late.tcl`: `proc ::T::prefix {} {foreach x {1} {helper}}`, `::T::prefix`, then `proc ::T::helper {} {return done}` after the call.
  tclsh: `invalid command name "helper"`. BASE=2 (rejected). MERGED=0 (falsely accepted).
- `cases/i_never_called.tcl`: `proc ::T::prefix {} {foreach x 1 {helper2}}`, `proc ::T::setup {} {proc ::T::helper2 {} {}}`, then `::T::prefix`.
  tclsh: `invalid command name "helper2"`. BASE=2. MERGED=0.
- `cases/i_late_inbody.tcl`: the helper is declared inside a never-called `::T::pre`. BASE=2. MERGED=0.
- A direct body call (`proc ::T::prefix {} {helper}` with a later `proc ::T::helper`) was already falsely accepted in BASE (`cases/i_late_direct.tcl`, BASE=0, MERGED=0). The PR extends that pre-existing weakness to the loop and `eval` bodies it newly walks, so a never-defined command is still rejected (`cases/w31.tcl`, `w32.tcl`).
- Severity: new false acceptance on a narrow shape, an extension of a pre-existing weakness. It is the same family as the #3202 namespace-existence gap, but it is about command existence at that point, which #3202 does not mention.

### F4. Variable-read errors in a script run through `eval $ninja` (NEW, low severity)
`cases/f_arg_setx2.tcl`: `proc ::T::prefix {ninja} {eval $ninja}`, called as `::T::prefix {set x}`.
- tclsh: `can't read "x": no such variable`. BASE=3 (rejected). MERGED=1 (accepted).
- It is a new acceptance only via the new bound-script path, but the underlying gap is pre-existing: `proc ::T::prefix {} {set x}` (`cases/g_set_direct.tcl`) is accepted by both BASE and MERGED (1 diagnostic, a variable warning only). Errors from unset-variable reads are not modelled at all.
- Severity: nit, pre-existing class.

### Other pre-existing false acceptances (BASE and MERGED the same; not introduced by this PR)
Each prefix below makes tclsh stop, yet BASE and MERGED accept (cases `cases/NAME.tcl`):
- `coroutine c1 apply {{} {error stop}}` (`d_coro`): tclsh `stop`.
- `eval error stop` (multi-word literal eval, `w15`): tclsh `stop`.
- `namespace delete ::T` (`h_nsdelete`) and `namespace eval ::T {namespace delete ::T}` (`h_nsr`): `invalid command name "::T::mkdialect"`.
- `uplevel 1 {helper}` called from `::` (`h_uplevel_ns`): `invalid command name "helper"`.
- `set x(1) 2; set x` (`w29`): `variable is array`.
- `upvar 1 nosuch y; set y` (`w33`): `no such variable`.
- `info nosuch` and `namespace nosuch` (`w34`, `w35`): `unknown or ambiguous subcommand`.
- `expr {1/0}` (`w27`): `divide by zero`.

## 3. Performance
Debug builds, `/home/user/tcl-lsp/tmp/tcllib-2.0/modules/clay`, `tcl diag --dialect tcl8.6`:

| Input | BASE | MERGED |
|---|---|---|
| `clay.tcl` (59 diagnostics) | 21.2 s | 22.8 s |
| `build/dialect.tcl` (3 diagnostics) | 4.2 s | 4.0 s |
| `build/metaclass.tcl` (23 diagnostics) | 3.5 s | 2.9 s |
| whole `clay` dir (1070 diagnostics, 3 inputs) | 43.7 s | 44.3 s |

Diagnostic counts are identical; I did not diff the individual diagnostics. No blowup.

## 4. Tests
Not run. Running the touched crate's tests needs a rebuild and disk is tight.

## 5. Test vectors
None. PR files: `docs/design/analysis/name-resolution.md`, `docs/generated/registry-axes.md`, `rust/tcl-compiler/src/analyser/{commands,handlers}.rs`, `rust/tcl-compiler/src/lowering/mod.rs`, `rust/tcl-compiler/tests/analyser.rs`. There are no runtime/rust parity vectors, and none are needed (static analyser change only).
