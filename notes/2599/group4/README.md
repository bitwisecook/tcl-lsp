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

## Fix status (2026-12-08)

First full server run failed one assertion I added: definition on the literal qualified receiver
`puts [::other::C make]` (0-based 13,18) returned nothing. The instance-method definition path only consulted
substitution receivers. Added a written-receiver branch that reuses `references::class_object_command` and
`class_object_method` (same resolver as references). tcloo_dispatch e2e: 7 passed.

Fresh probe (wt-2599 probe copy, binary mtime 2026-12-08T20:26:53Z, stale false), fixed-lsp.txt:
- a.tcl refs at (4,27): (2,36), (4,27), (11,29) — `other` excluded; lens `make` lib "2 references", other "1 reference"
  (resolved, agree yes); definitions (2,37)->(4,27), (11,30)->(4,27), (13,18)->(8,27); rename to build edits the three lib sites only.
- b.tcl refs at (4,11): (1,32), (4,11), (9,29), (14,8); lens "3 references"; definitions (9,30) and (14,9) -> (4,11);
  (12,37) on `[info object class $d] make` -> none (D does not inherit C's per-object methods); rename edits all four.
- Renamed programs vs originals (rename-cmp.txt): MATCH 8.6.18, 9.0.5, 9.1.0. 8.4.20/8.5.19 both fail with
  `invalid command name "oo::class"`; cmp reports MISMATCH only because errorInfo echoes the edited source line and
  file name.
- Oracle (oracle-fixed.txt): a.tcl lib|lib|other; b.tcl c|c|c|1|unknown method "make"...|c on 8.6/9.0/9.1.

Suites: tcl-lsp-core 3715 passed; tcl-lsp-server 2472 passed 6 ignored. make rust-check first failed on
clippy::too_many_lines (instance_method_definition 105/100); extracted class_object_method_definition, tcloo e2e
82 passed, core rerun 3715 passed, make rust-check exit 0, make prep-pr exit 0. KCS references page updated.

Commit 1e8682f0 on claude/group4-2599, PR https://github.com/bitwisecook/tcl-lsp/pull/2797.

## Review round 1 (PR #2797, head 1e8682f0)

Codex P2 (object_methods.rs:421): with `namespace eval user { namespace import ::lib::C; C make }` the class-object scan
had no import aliases, so references, lens, rename (and, found while checking, definition) missed the call. Oracle
imp.tcl prints `lib` on 8.6.18, 9.0.5, 9.1.0; the fully renamed imp-renamed.tcl matches.

Red on 1e8682f0 with only the new e2e: `class_object_methods_follow_an_explicit_class_import_2599 ... FAILED left: {}
right: {(7, 12)}` (red-import-e2e.log). Fix: receivers.import_aliases = explicit_import_aliases(analysis) in the scan;
class_object_command treats explicit import aliases as candidates and maps them to the source class. tcloo e2e 8
passed; tcl-lsp-core 3715 passed; tcl-lsp-server 2473 passed 6 ignored; make rust-check 0; make prep-pr 0.
Commit 189e8377 pushed; replied on the thread and resolved it.
