# #2313 — `incr` of an absent variable under 8.4

Owner: group 2 agent.

- GitHub: no assignee/PR/branch. "Verified fixed on `work`" (49f43add95) is on the separate `origin/work` line.
- C oracle `probe.tcl` → `c-<release>.txt`. 8.4.20 raises `can't read "n": no such variable` (elements:
  `no such element in array`; missing array: `no such variable`) at top level, with an amount, through `eval` and a
  dynamic command word, in a proc local, local element, upvar link to a missing variable; no variable is created.
  8.4 also propagates an erroring read trace (`can't read "tv": STOP`) where 8.5+ swallow it and leave errorCode
  `NONE` (8.5) or `TCL READ VARNAME` (8.6–9.1).
- Fresh tclvm before (`vm-before.txt`, rust d7c1f7b7 + unrelated interp change): 8.4 creates the variable in every
  row and swallows the trace error; 8.5–9.1 rows match except the swallowed-trace errorCode (VM leaves none) — that
  code belongs with #2342.
- Owner: the registry already states the release fact — `CellUpdate::Increment.creates_absent_under(target)`
  (`tcl-registry/src/value_transfer/cell_update.rs:134`), which the compiler uses. VM `read_for_update`
  (interp.rs:12559) / `cmd_incr` (command.rs:1284) / `incr_var` (exec.rs:7091) should consult it.

## Fix (branch `claude/incr-84-absent-2313`, from rust d7c1f7b7)

- `tcl_registry::value_transfer::creates_absent_in(safe_on_uninit, release)`: the release predicate
  `CellUpdateSemantics::creates_absent_under` already applied, lifted so the runtimes ask the same question.
- tcl-vm `Vm::read_for_incr` (used by `cmd_incr` and `incr_var`, i.e. the command and every INCR_* opcode) and
  runtime `Interp::read_for_incr` (used by `cmd_var::incr_cmd`, `builtins::incr` with and without the tower, and so
  by `tcl_codegen_var_incr`/`tcl_codegen_slot_incr_i64`). The registry is only asked on a miss.
- Removed the now-unused runtime `read_cell` (no-tommath build).

## Evidence

- tcl-vm `cross_version_vars_e2e::incr_of_an_absent_cell_follows_the_selected_release` (also asserts each pinned
  tclsh): red `red.log` (VM created under 8.4), green `green.log`.
- runtime `tests/incr_absent_release.rs`: red `runtime-red.log`, green `runtime-green.log`.
- Fresh product: `vm-after.txt`, `runtime-after.txt` — every absent-cell row matches on all five; remaining diffs
  are C124/C125 (error codes).
