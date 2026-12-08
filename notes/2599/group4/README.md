# #2599 group 4: methods installed on a class object

Base: `origin/rust` d7c1f7b7, fresh debug server. Positions are 0-based (LSP). Full probe output: base-lsp.txt.

Oracle (`tclsh8.6`, `tclsh9.0`, `tclsh9.1` 8.6.18/9.0.5/9.1.0): `a.tcl` prints `lib|lib|other`; `b.tcl` prints
`c|c|c|1|unknown method "make": must be create, destroy or new` (objdefine on C is not inherited by D's class object).

Baseline LSP:
- a.tcl references at 4:27 (`lib::C` make): only the two declarations 4:27 and 8:27, `lib` and `other` merged; no calls.
- a.tcl lenses: both `make` declarations `0 references`.
- a.tcl definition at 11:30 (`[info object class $o] make`) and 2:37 (`[self class] make`): 0 locations.
- a.tcl rename 4:27 → build: edits both declarations (4:27, 8:27) and none of the calls, so all three calls fail.
- b.tcl (braced `oo::objdefine C { method make ... }`) references at 4:11: declaration only; definition 9:30: 0 locations.

## Red first through the LSP (2026-12-08)

The extended e2e file from claude/group4-2599 applied to the baseline checkout (/home/user/tcl-lsp at d7c1f7b7) and reverted after:

    cargo test -p tcl-lsp-server --test e2e tcloo_dispatch_references

5 passed, 2 failed (red-e2e.log):
- class_object_receivers_find_methods_installed_on_the_object_2599: references `left: {}` vs the declaration plus the class-object call (0-based (2,36), (11,29)).
- class_object_methods_from_a_braced_objdefine_are_not_inherited_2599: only the declaration (14,8); the two `C make` calls (1,32), (9,29) are missing.
