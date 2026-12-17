# Extend source-mapped Tcltest analysis after 2.2.8

The registry selects caller-frame phases for both `test` imported from `::tcltest` and `::tcltest::test`. #3066 lets W210 read those phases in order at their source locations. The optimiser, T100 and navigation still see an opaque invocation. Use the selected phases and source maps when evaluating support for each consumer. Retain the trusted command-head requirement and the early-read controls from #2117.

The release also defers the following W210 proofs.

- Prove variable existence on all whole-loop exit paths, including zero iterations, loop-local exit and execution trace controls. Keep warning on a genuine read after a reachable break.
- Follow a selected script's alias only when the target cell and frame are proven. Keep the before-binding and different-frame controls.
- Use the existing dictionary body plan when the exact key set is known. The Tcltest projection treats an immediate resolver-described body without a plan as unknown, which preserves the named dictionary input and other proven reads. [Native and product controls](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/release-2.2.8/tcltest-baseline/control-review/resolver-body)
- For `trap {}`, prove the runtime `-errorcode` is a well-formed list before selecting the handler. Native Tcl leaves a malformed errorcode unmatched, even with the empty prefix. The valid-errorcode control still produces a conservative W210. [Native and settled product controls](https://github.com/bitwisecook/tcl-lsp/tree/19aabc11/notes/release-2.2.8/tcltest-baseline/control-review/completion-routes)

The [2.2.8 Tcltest audit](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/release-2.2.8/tcltest-baseline) includes the imported and qualified fixtures, pinned Tcl reference runs and expected source positions.
