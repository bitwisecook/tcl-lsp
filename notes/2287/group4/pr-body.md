## Summary

Fixes #2287.

- Moving `namespace import ::tcltest::*` from the top level into `namespace eval ::nativeTest {` stopped the editor from recognising `test` there. In the reporter's file, all 22 `-body` and 22 `-result` options lost their decorator colouring, and `set` function tokens inside test bodies fell from 8 to 2. The command-binding realm collected imports in a global pre-pass that skipped nested `namespace eval` bodies, so the scoped import bound nothing.
- The realm walk now applies `namespace import` and `namespace forget` in source order, in the namespace each is written in. This follows Tcl's import rules:
  - without `-force`, an import that would replace an existing command fails and imports nothing from that pattern onward;
  - `-force` replaces;
  - a later definition replaces an import;
  - a forget vacates the binding;
  - a relative pattern resolves from the destination namespace;
  - at document level, a name the dialect already provides keeps its built-in identity.
- Glob patterns read a registry export index built once, on the first glob in the document. Exact imports never enumerate the registry.
- The registry's `NamespaceTransition::Import` records `-force`, and `StateTransitions::namespace_transitions()` exposes the ordered facts to the walker.

Not changed here: the registry marks only `tcltest::test` as namespace-exported, while Tcl exports 40 or 41 tcltest commands. So `namespace import ::tcltest::*` still binds only `test`. That registry data gap is tracked as audit finding C148.

## Validation

- [x] Red first through the LSP: `tcltest_import_colours_only_subsequent_calls_in_the_destination_namespace` fails on the `rust` baseline (d7c1f7b7) with `line 6: -body left: Some("string") right: Some("decorator")`.
- [x] Fresh token probe on the reporter's `native.test` (`tcl-probe` `LspSession`, `--require-fresh`, settled). The moved-import variant now matches the original: 22 `-body` and 22 `-result` decorators, 8 `set` and 22 `test` function tokens. The baseline gave 22/22 string and 2 `set`.
- [x] Realm unit controls (`-force`, unforced collision, `te?t` glob, forget, later proc, relative top-level pattern) agree with Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 via `namespace origin`.
- [x] `cargo test -p tcl-registry` (1469 passed), `-p tcl-compiler` (10523 passed), `-p tcl-lsp-server` (2471 passed), one at a time
- [x] `make rust-check` (after lowering the `realm.rs` registry-axes ratchet pin from 1 to 0: the removed pre-pass was its only site) and `make prep-pr`

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? Yes: realm import facts are now scoped and ordered.
- [x] The realm module documentation describes the scoped import pass, and the command-option highlighting KCS page describes scoped imports.
- [x] No diagnostic or optimisation codes were added or changed.
- [x] No new design doc.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HVCSLSGSK2VhNX9ug
