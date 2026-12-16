# Chunk 13 validation: #2952 (C217) TclVM half, PR #3063

**Verdict: PASS.** The fix works and causes no regressions. Three older TclVM fidelity gaps are noted below. They are outside the fix's scope, and the pre-fix build has all three.

## Build used

- Merge `8fd3a91910e491555a81da4e7985c765c16b0ff7` (2026-12-16 18:57:35 UTC), clean worktree `/home/user/rc`.
- The `tclvm` binary I was given was **stale**: its mtime was 16:51:27, before the merge commit. I rebuilt it with `cargo build -p tcl-cli -p tcl-vm-cli --bin tcl --bin tclvm`. The binaries used are `/home/user/rc/target/debug/tclvm` (19:44:45) and `/home/user/rc/target/debug/tcl` (19:43:37 for `tcl dis`).
- Reference interpreters: `~/.local/bin/tclsh{8.4,8.5,8.6,9.0,9.1}`.
- Pre-fix control: I built first parent `8fd3a91910^1` in a scratch worktree with a separate target directory. Both have since been deleted.

## Counts

| Run | Fixed build | Pre-fix build |
|---|---|---|
| Chunk replay `replay-2952.py`, run from a scratch copy | **20/20** | 0/20 |
| My suite `run.py`: 16 fixtures x 5 releases, exec mode plus `source` mode for non-`err-*` files | **129/135** | 28/135 |

The suite separates the two builds clearly. The pre-fix build also fails the top-level variants, so the old `push_lit("$name")` path was broken at top level as well.

All 6 remaining mismatches are pre-existing. None is in a computed-name path the fix touched.

| Fixture | Release | Expected (tclsh) | Got (TclVM) | Pre-fix build |
|---|---|---|---|---|
| `fx/scalar-top.tcl` (exec, source) | 8.4 | `setwide -1294967302 ...` (32-bit wrap) | `setwide 2999999994 ...` | same gap |
| `fx/array-top.tcl` (exec, source) | 8.4 | `whole -1294967257 ...` | `whole 3000000039 ...` | same gap |
| `fx/errors-caught.tcl` (exec, source) | 8.6 | errorCode `TCL VALUE INTEGER` | `TCL VALUE NUMBER` | same gap |

Repro: `python3 run.py`, then read `results.json`.

## Bytecode (`tcl dis --dialect tcl9.1`, files in `dis/`)

Computed forms after the fix:

- `return [incr $name]` gives `loadScalar name; incrStkImm +1`.
- `${name}(k)` gives `loadScalar; push "(k)"; strcat 2; incrStkImm +1`.
- An amount outside -128..127, or a dynamic amount, gives `incrStk`.

These match `::tcl::unsupported::disassemble` on tclsh 9.1 exactly. Before the fix the same forms gave `incrScalarImm %v2 "$name"` and `"${name}(k)"`.

Literal controls are the same kind before and after the fix: `incrScalarImm %v0 "n"`, `incrScalar`, and `incrScalarImm "$n"` for `{$n}`. The full-amount form `[incr a\ b]` uses `incrStkImm`.

## Older issues found (not caused by #3063)

1. **8.4 32-bit `incr` wrap is not emulated.** The trigger is a top-level variable whose value is already a pure int.
   `set n 40; incr n; incr n 3000000000; puts $n`
   tclsh8.4 prints `-1294967255`; TclVM `--tcl-version 8.4` prints `3000000041`. Inside a proc both give `3000000041`.
2. **8.6 `incr` non-integer errorCode is wrong.** It happens on every path: literal, computed and `eval`.
   `set n abc; catch {incr n}; puts $::errorCode`
   tclsh8.6.18 prints `TCL VALUE INTEGER`; TclVM prints `TCL VALUE NUMBER`. 8.5, 9.0 and 9.1 print `NUMBER` and match.
3. **8.4 errorInfo for a literal missing array element.**
   `proc q {} {incr a(k)}; q`
   TclVM adds the line `(reading value of variable to increment)` and then `invoked from within`; tclsh8.4 prints `while executing`. The computed form `incr ${n}(k)` matches.
4. **8.4 invalid-octal amount wording.**
   `proc l {} {set n 1; incr n 08}; catch l r; puts $r`
   TclVM drops the suffix ` (looks like invalid octal number)`. All paths are affected.
5. **Bytecode only, no behaviour change.** A literal value-position `[incr a(k)]` compiles to `incrScalarImm` on a separate local named `"a(k)"`. C Tcl uses `push "k"; incrArrayImm %v(a)`. My probes found no behaviour difference: `info locals`, `upvar 0 a(k)`, `unset a` and a missing element all match.

## Coverage

All fixtures are in `fx/`, with a proc variant and a top-level variant of each:

- Scalar and array-element computed names in `return [...]`, `set x [...]` and bare `incr`, with amounts of 1, -3, ±127/128, 1000, 3000000000, a dynamic amount and a wide value. One case checks that the name and the amount are each evaluated once, in order.
- Names that resolve through `global`, `variable`, `upvar` (including an element), `::ns::v`, `::ns::arr(k)`, a relative name inside `namespace eval`, and a missing or new array.
- A computed name that is a local's name (aliasing), with literal controls.
- Errors: non-integer value and amount, an array name without an element, and an element of a scalar. Each is checked both caught (message and errorCode) and uncaught (stderr and exit status).
- `append`, `lappend`, `set` and `info exists` with computed names.

I also ran extra probes in scratch: `incr` inside `expr`, `if`, `while`, `switch`, string interpolation, `foreach` and `dict`, and amount spellings `0x10 0o10 0b11 +5 " 5" 1_0 1e2` and others. All of them matched on all five releases except item 4.
