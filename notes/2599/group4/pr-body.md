## Summary

Fixes #2599. Also fixes audit finding C12.

- A method installed on a class object with `oo::objdefine C method m` (or the braced `oo::objdefine C { method m … }`) had no references, no code-lens count, no definition from its call sites, and a rename that edited the declaration only. On Tcl 8.6, 9.0 and 9.1 such a method is reached through `C m`, `::ns::C m`, `[self class] m` inside C's methods, and `[info object class $o] m`.
- A shared `class_object_method` resolver in `references/object_methods.rs` matches the per-object record whose literal receiver resolves, in its own namespace, to the class the call names. References, code lens, rename and definition all use it. It reuses the registry-driven `class_object_receiver_class` and the retained analysis, with no reparse at request time.
- Per-object methods are not inherited. A subclass's `[info object class $d] m` is not a reference, matching Tcl's `unknown method "make"`. A same-named method on a same-tailed class in another namespace stays separate.
- The references KCS page describes the class-object form.

Not changed here: renaming an objdefine method onto the name of the class's own `self method` is still offered. That is pre-existing on `rust` and tracked as audit finding C137.

## Validation

- [x] Red first through the LSP: on the `rust` baseline (d7c1f7b7), `class_object_receivers_find_methods_installed_on_the_object_2599` gets no references and `class_object_methods_from_a_braced_objdefine_are_not_inherited_2599` finds only the declaration.
- [x] Fresh probe (`tcl_probe.py lsp --require-fresh`, worktree binary), 0-based positions:
  - `a.tcl` references at (4,27): (2,36), (4,27), (11,29).
  - Resolved lenses: "2 references" for `::lib::C make` and "1 reference" for `::other::C make`.
  - Definitions: (2,37)→(4,27), (11,30)→(4,27), (13,18)→(8,27).
  - `b.tcl` references at (4,11): four sites. Definition from `[info object class $d] make` is empty.
- [x] Renamed programs match the originals on 8.6.18, 9.0.5 and 9.1.0. On 8.4.20 and 8.5.19 both fail with `invalid command name "oo::class"`; only the echoed source line in errorInfo differs.
- [x] `cargo test -p tcl-lsp-core` (3715 passed), `cargo test -p tcl-lsp-server` (2472 passed, 6 ignored)
- [x] `make rust-check` and `make prep-pr`

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No; LSP resolution only.
- [x] No design doc change needed.
- [x] No diagnostic or optimisation codes were added or changed.
- [x] No new design doc.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HVCSLSGSK2VhNX9ug
