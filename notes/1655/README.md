# #1655 Clay factory-prefix proof

Analyse Tcllib 2.0 `modules/clay/clay.tcl` under `tcl9.0` and inspect `class_factories()` for `::clay::class` and `::clay::dialect::MotherOfAllMetaClasses`. An exploratory probe linked against the fresh frame-alias build recorded the computed `::clay::class` class and the literal metaclass factory. The computed class's factory was absent.

Replace only the `::clay::PROC` helper in a local copy of the source. Removing `if {[info commands $name] ne {}} return`, removing `eval $ninja`, and removing both leave the same result on the full corpus. [Original bisection](https://github.com/bitwisecook/tcl-lsp/pull/1652) [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/1655#issuecomment-7719948794)

For the native control, add Tcllib's `modules` directory to `auto_path`, source the original Clay file, and run `::clay::class create ::AuditClayFactoryControl {method value {} {return value}}`. Create an instance and call `value`. Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each report a class and return `value`. Tcl 8.4 rejects the multi-version `package require` form and Tcl 8.5 fails the Tcl release requirement. Dedicated issue-worktree verification follows. [Class navigation control](../1956/README.md)

The source ending immediately after `::clay::dialect::create ::clay` records the literal metaclass factory and omits the computed class and factory in all four variants. The class record seen in the whole-file replay therefore needs later corpus evidence.

The dedicated `codex/audit-1655-clay-prefix` worktree starts from `rust` `4aea90ba6`. The new analyser tests use the existing computed metaclass fixture and isolate the two prefix limits. The native [conditional return](repros/conditional-return.tcl), [empty default script](repros/defaulted-eval.tcl) and [unmodified prefix](repros/control.tcl) each print `1 went` with empty stderr. The [error return](repros/conditional-error.tcl) and [supplied error script](repros/bound-eval-error.tcl) each exit 1 with `stop` and no stdout. These outcomes agree on Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. Tcl 8.4 and the pinned Tcl 8.5 build lack the required TclOO command. Run `tclsh9.0 repros/conditional-return.tcl` for the first control, and `cargo test --locked -p tcl-compiler --test analyser clay_prefix_ -- --nocapture` for the two prepared regressions.

The dedicated worktree fast-forwarded to `rust` `f95c03d89`, with the same patch identity for both prepared regressions. Its fresh baseline follows the Clay navigation work.

The third prepared regression covers the [supplied ensemble script](repros/supplied-eval.tcl). Tcllib's helper receives a nonempty fourth argument in several calls before it constructs the metaclass. All six Tcl 8.6–9.1 builds print `1 went value` and exit 0 with empty stderr. The test checks that the factory is visible after the bound script updates the ensemble map.

The same six interpreters accept each of the four source variants through `::clay::dialect::create ::clay`. All 24 runs construct both classes and return `value` from an instance. On the whole corpus, the original and the variant without the early return still pass. Removing `eval $ninja` stops the whole corpus later with an unknown `dict is_dict` subcommand. The through-create slice is the positive reference for all four variants.
