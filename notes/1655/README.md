# #1655 Clay factory-prefix proof

Analyse Tcllib 2.0 `modules/clay/clay.tcl` under `tcl9.0` and inspect `class_factories()` for `::clay::class` and `::clay::dialect::MotherOfAllMetaClasses`. An exploratory probe linked against the fresh frame-alias build recorded the computed `::clay::class` class and the literal metaclass factory. The computed class's factory was absent.

Replace only the `::clay::PROC` helper in a local copy of the source. Removing `if {[info commands $name] ne {}} return`, removing `eval $ninja`, and removing both leave the same result on the full corpus. [Original bisection](https://github.com/bitwisecook/tcl-lsp/pull/1652) [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/1655#issuecomment-7719948794)

For the native control, add Tcllib's `modules` directory to `auto_path`, source the original Clay file, and run `::clay::class create ::AuditClayFactoryControl {method value {} {return value}}`. Create an instance and call `value`. Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each report a class and return `value`. Tcl 8.4 rejects the multi-version `package require` form and Tcl 8.5 fails the Tcl release requirement. Dedicated issue-worktree verification follows. [Class navigation control](../1956/README.md)

The source ending immediately after `::clay::dialect::create ::clay` records the literal metaclass factory and omits the computed class and factory in all four variants. The class record seen in the whole-file replay therefore needs later corpus evidence.

The dedicated `codex/audit-1655-clay-prefix` worktree starts from `rust` `4aea90ba6`. The new analyser tests use the existing computed metaclass fixture and isolate the two prefix limits. The native [conditional return](repros/conditional-return.tcl), [empty default script](repros/defaulted-eval.tcl) and [unmodified prefix](repros/control.tcl) each print `1 went` with empty stderr. The [error return](repros/conditional-error.tcl) and [supplied error script](repros/bound-eval-error.tcl) each exit 1 with `stop` and no stdout. These outcomes agree on Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. Tcl 8.4 and the pinned Tcl 8.5 build lack the required TclOO command. Run `tclsh9.0 repros/conditional-return.tcl` for the first control, and `cargo test --locked -p tcl-compiler --test analyser clay_prefix_ -- --nocapture` for the two prepared regressions.

The dedicated worktree fast-forwarded to `rust` `f95c03d89`, with the same patch identity for both prepared regressions. Its fresh baseline follows the Clay navigation work.

The third prepared regression supplies an ensemble script. Tcllib's helper receives a nonempty fourth argument in several calls before it constructs the metaclass. All six Tcl 8.6–9.1 builds print `1 went value` and exit 0 with empty stderr. The test checks that the factory is visible after the bound script updates the ensemble map. Passing `::T::absent` instead of `::T::known` in the conditional-return fixture takes the fallthrough branch and still prints `1 went` on all six builds. [Supplied script](repros/supplied-eval.tcl) [Conditional control](repros/conditional-return.tcl)

The same six interpreters accept each of the four source variants through `::clay::dialect::create ::clay`. All 24 runs construct both classes and return `value` from an instance. On the whole corpus, the original and the variant without the early return still pass. Removing `eval $ninja` stops the whole corpus later with an unknown `dict is_dict` subcommand. The through-create slice is the positive reference for all four variants.

The [procedure completion control](controls/proc-eval-completion.tcl) runs the same bound scripts through a procedure's `eval`. Across all eight Tcl pins, an empty script falls through, a plain `return` supplies the procedure's successful result, and an error, error-coded return, or unhandled loop completion fails the caller. `return -level 0` falls through on Tcl 8.5–9.1. Tcl 8.4.20 rejects the option. Run `tclsh9.0 controls/proc-eval-completion.tcl` and repeat on each pin.

The dedicated `f95c03d89` baseline is building fresh CLI, LSP and TclVM products. The probe covers the original Clay source and the source through the factory creation call. It records class symbols, definitions and CLI and settled LSP diagnostics before the three fail-first tests.

The fresh baseline reproduced the missing factory for the full file and the through-create slice. All three Tcl profiles show one class in the slice. The dialect creation call has a definition, and both the computed class factory and its consumer method have zero definitions. All 48 CLI and settled LSP diagnostic comparisons agreed. In the full and sliced native creation controls, all six TclOO pins print `1 value` with exit 0 and empty stderr. Tcl 8.4 and 8.5 stop at the package prerequisite.

The three tests in `91306e0fe` failed at their expected factory assertions. Run `cargo test --locked -p tcl-compiler --test analyser clay_prefix_ -- --nocapture`. The bound ensemble script also exposed a TclVM runtime defect and a separate W001 on its mapped subcommand. [Runtime and diagnostic fixtures](../3040/README.md)

## Bound script controls

In `repros/defaulted-eval.tcl`, prepend `set other 1` or `set ninja {error replaced}` to the helper's `eval $ninja`. The first still prints `1 went`, and the second stops before the factory with `replaced`. Using `upvar 0 ninja alias` and setting `alias` to the error script produces the same error. Supplying `{return done}` to a required script parameter succeeds even when `error unreachable` follows the helper's `eval`. Supplying `{return {done}junk}` reports an extra character after the close brace and never creates the factory.

Replacing the conditional guard in `repros/conditional-return.tcl` with `{[error stop] ne {}}` likewise prevents factory creation. A helper with `if {[info commands $name] ne {}} return` followed by `proc $name $arglist $body` preserves the empty default script and reaches the factory when called with an unused qualified command name, `{}` formals and a `{}` body.

All 56 native comparisons agree across the eight Tcl pins. The six TclOO pins cover the outcomes above, and Tcl 8.4 and 8.5 stop at the TclOO prerequisite. The conditional-return test build is queued after the Tk checks.

The focused conditional-return regression passed with `bb6fa81e8`. Both the normal return and the fallthrough reach the factory. The error-coded return still stops the caller.

## Tcllib parent branch

Use the pinned Tcllib 2.0 `modules/clay/clay.tcl`. Stop just after the `::clay::dialect::create ::clay` call on line 1008. For the analysis reduction, blank the ten top-level `::clay::PROC` invocations on lines 451–529, 663–669 and 677–704, including their bodies. The original `f95c03d89` analyser still reports the literal `::clay::dialect::MotherOfAllMetaClasses` and omits both the computed class and its factory. In the same reduction, blanking lines 838–846 restores both. Those lines contain the two `apply` calls in the `else` arm for a supplied parent. Retaining either the `foreach` that builds aliases or both namespace export calls preserves the restored result. This reduction exercises the analyser and is separate from the whole-file Tcl execution control.

In the small metaclass fixture, give `::T::mkdialect` an empty default parent and put `apply [list parent {error unreachable_parent} ::T] $parent` in the nonempty-parent arm before the creation. Tcl 8.6–9.1 prints `1 went` with the default. A supplied parent reports `unreachable_parent` and never reaches the factory. The eight pinned interpreters agree with their TclOO release floor across all 16 runs. Commit `fbd0d6870` adds this test and the frame-value, alias and syntax controls. Its fail-first run is queued after the structural Clay checks.

The whole Clay file and the through-create slice were also run with their original helper calls intact, with and without the two parent imports. All 32 native runs agree on the release-specific outcomes. The six TclOO pins print `1 value`, exit 0 and produce empty stderr in both scopes. Tcl 8.4 and 8.5 stop at the package prerequisite.

At `fbd0d6870`, the repeated `clay_prefix_` run passes the normal conditional return and fails the other six regressions at their reported conditions. The known default still cannot select the normal parent branch. Candidate `7b85ad2ad` passes the existing argument bindings to the shared branch selection proof. Its focused run follows the active structural tests. The procedure's bound `eval` and its frame effects remain separate work within the same issue.

## C246 Completion of a return operand in a factory prefix

In the [normal fixture](repros/return-done.tcl), `return done` ends the prefix procedure successfully and the caller creates `::T::D::class`. In the [error fixture](repros/return-error.tcl), `return [error stop]` never returns normally. All six Tcl 8.6–9.1 pins print `1` for the class on the normal path and exit 1 with `stop` before the class creation on the error path. Tcl 8.4 and 8.5 stop at the `oo::class` prerequisite for both fixtures. [16 native results](repros/return-operand-factory-native.json)

An exploratory replay using fresh products from the Tk worktree at `d86dbe7e0` reports both classes in settled LSP on the error path under Tcl 9.0. Both products have empty diagnostics on both fixtures. This is the same prefix completion proof as the bound `eval` cases. Dedicated replay and the fail-first factory regression follow the bound-branch check. [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/1655#issuecomment-7759653237)

The same fresh exploratory products reproduce the false definition on all three TclOO profiles. On the Tcl 8.6, 9.0 and 9.1 profiles, definition at `::T::D::class` points to the computed creation on both paths. All six CLI and settled LSP diagnostic pairs agree. The dedicated checker queries that qualified call site as well as the document symbols.

The focused `clay_prefix_uses_the_default_to_select_the_dialect_branch` test passed on `7b85ad2ad`, including its supplied-parent control. Commit `b8534832a` adds a separate fail-first test for the C246 normal-return and aborting-operand fixtures. The C246 product replay and regression are queued in the dedicated issue worktree after the fresh #2065 checks. Run `cargo test --locked -p tcl-compiler --test analyser clay_prefix_keeps_errors_from_a_return_operand -- --nocapture` for the focused regression.

The [normal substitution control](repros/return-list-control.tcl) uses `return [list done]` before the factory call. All six TclOO pins create the same class as the literal return and exit 0 with empty stderr. Tcl 8.4 and 8.5 stop at the TclOO prerequisite. Fresh exploratory Tk-worktree products at `b3ff828f8` preserve the normal literal and substitution controls. They still navigate to the computed class after the aborting operand. The dedicated runner now checks all three fixtures on the three TclOO profiles. [Eight pinned runs](repros/return-list-native.json) [Nine exploratory product comparisons](repros/return-operand-exploratory-b3ff828f.json)

Fresh dedicated products at `b8534832a` agree on all nine return-operand diagnostic comparisons. Settled LSP still navigates to the computed class after `return [error stop]` on all three TclOO profiles. Both the literal and the successful substitution controls retain the class and its definition. The focused analyser regression failed at the expected `[error stop]` assertion. [Dedicated replay](repros/return-operand-fresh-b8534832.json)
