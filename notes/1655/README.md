# #1655 Clay factory-prefix proof

Analyse Tcllib 2.0 `modules/clay/clay.tcl` under `tcl9.0` and inspect `class_factories()` for `::clay::class` and `::clay::dialect::MotherOfAllMetaClasses`. An exploratory probe linked against the fresh frame-alias build recorded the computed `::clay::class` class and the literal metaclass factory. The computed class's factory was absent.

Replace only the `::clay::PROC` helper in a local copy of the source. Removing `if {[info commands $name] ne {}} return`, removing `eval $ninja`, and removing both leave the same result on the full corpus. [Original bisection](https://github.com/bitwisecook/tcl-lsp/pull/1652) [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/1655#issuecomment-7719948794)

For the native control, add Tcllib's `modules` directory to `auto_path`, source the original Clay file, and run `::clay::class create ::AuditClayFactoryControl {method value {} {return value}}`. Create an instance and call `value`. Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each report a class and return `value`. Tcl 8.4 rejects the multi-version `package require` form and Tcl 8.5 fails the Tcl release requirement. Dedicated issue-worktree verification follows. [Class navigation control](../1956/README.md)

The source ending immediately after `::clay::dialect::create ::clay` records the literal metaclass factory and omits the computed class and factory in all four variants. The class record seen in the whole-file replay therefore needs later corpus evidence.
