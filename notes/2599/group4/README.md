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
