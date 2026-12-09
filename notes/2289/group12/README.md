# #2289 — group 12 (C8)

Branch claude/great-wozniak-qjg1pn-2289 on rust 19214ec986. commit deb7971e55, PR #2844.

## Fault

W140 was decided as the walk met each `interp eval`. It also took any
creation inside a procedure body, the first time the walk saw it, as proof
the child exists. The walk visits a proc body at its definition, so the
`interpreters` map already held the child when a later load-time eval was
reached.

- An uncalled creator silenced W140, though every release raises.
- A body eval that runs only after a later creation drew W140, though
  every release runs it clean.

## Fix

The walk queues each eval it cannot settle. `flush_w140_diagnostics` (new
`diagnostics/interp_existence.rs`) decides the queue after
`finalise_invocation_resolutions`:

- A body eval counts any creation in the file (`created_interp_keys`).
- A load-time eval counts a load-time creation the walk has already met.
  Each `InterpState` carries `load_time`, and a body re-creation does not
  clear it.
- A load-time eval counts a body creation only when `reachable_call_offsets`
  reaches the procedure first, or when the procedure's name occurs beyond
  its declarations and resolved calls.

Both creation shapes record through `record_interp_creation`: `interp create`
and `set VAR [interp create name]`. It keeps body sites in
`possible_interp_creates`, now a map from key to offsets. A `rename` target
counts as created. Per-item analysis grafts each body's queued sites.

## Red

Only release_diagnostic_reports.rs applied to rust 14ab98ca7d:

```
cargo test -p tcl-compiler --lib -- 2289
creator_that_never_runs_first_leaves_the_child_missing_2289  left: []  right: [5]
creator_that_may_run_first_keeps_the_child_2289              left: [2] right: []
  (proc Use {} {interp eval vectorCoreChild ...}; proc New {} {interp create vectorCoreChild}; New; Use)
```

The first draft decided load-time evals against the whole `interpreters` map,
so it stayed red on the uncalled creator. The load_time flag fixes that.
Recording `set h [interp create ...]` in a body as a possible creation keeps
w15 (called creator) clean.

## Green

Run one at a time, with a per-worktree target and LANG=C.UTF-8:

```
cargo test -p tcl-compiler --lib -- 2289 interp_eval_in_a_body_is_decided_after_the_graft   4 passed
cargo test -p tcl-compiler --no-fail-fast    10529 passed, 0 failed (rust 14ab98ca7d)
make rust-check                              exit 0 (rust 19214ec986; ledger docs/generated/registry-axes.md regenerated: handlers.rs line shift)
make prep-pr                                 exit 0 (rust 19214ec986)
```

## Witnesses

The scripts are in witness/. tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0
all agree on every row. "Before" is `tcl-before` at 79857da256; "after" is
the fixed `tcl diag --json --dialect tcl8.6`.

| witness | tclsh 8.4.20 / 8.5.19 / 8.6.18 / 9.0.5 / 9.1.0 | W140 before (79857da256) | W140 after |
| --- | --- | --- | --- |
| `w1-uncalled.tcl` | raises (line 5) | — | 5 |
| `w2-called-before.tcl` | runs | — | — |
| `w3-proc-user.tcl` | runs | 2 | — |
| `w4-transitive.tcl` | runs | — | — |
| `w5-callback.tcl` | runs | — | — |
| `w6-uncalled-chain.tcl` | raises (line 5) | — | 5 |
| `w7-test-body.tcl` | runs | — | — |
| `w8-eval-before-call.tcl` | raises, caught | — | 4 |
| `w9-proc-eval-first.tcl` | runs | 2 | — |
| `w10-no-create.tcl` | raises (line 4) | 2,4 | 2,4 |
| `w11-proc-eval-lib.tcl` | runs | — | — |
| `w12-called-after.tcl` | raises (line 4) | — | 4 |
| `w13-loadtime-then-body.tcl` | runs | — | — |
| `w14-set-create-before-use.tcl` | runs | 2 | — |
| `w15-set-create-called.tcl` | runs | — | — |
| `w16-set-create-uncalled.tcl` | raises (line 4) | — | 4 |
| `w19-transitive-then-direct.tcl` | runs | — | — |
| `w20-dynamic-body.tcl` | runs | — | — |
| `w21-method-calls-creator.tcl` | no TclOO / no TclOO / runs / runs / runs | — | — |
| `w22-dynamic-caller.tcl` | runs | — | — |
| `w23-dynamic-grandcaller.tcl` | runs | — | — |

w17 and w18 put the eval inside `[...]`. Every release raises, and W140 is
silent both before and after the fix. That is new finding C186.

## Review follow-up (d3c4d89686)

Codex P2 findings on deb7971e55, both confirmed and fixed. Threads were
answered and resolved.

1. **Earlier transitive run.** With `Setup` (which calls `New`) run before the
   eval and a later direct `catch {New}`, W140 fired on line 4 (w19), though
   every release runs the script cleanly. `reachable_call_offsets` keeps the
   later direct call's offset. The fix is a new `earliest_runs` in
   interp_existence.rs: load-time calls are visited in offset order and
   propagated through the call graph. A call from a method body counts from
   offset 0 (w21).
2. **Dynamic ops dropped by the graft.** For w20, whole-file analysis gave
   W140 `[]` and per-item gave `[1]`. `BodyFragment` now carries
   `dynamic_interp_ops`, and the graft ORs it into the shell's flag.

w21 was already clean before the fix (New's name occurs beyond its resolved
calls). It is kept as a guard row.

```
cargo test -p tcl-compiler --no-fail-fast    10530 passed, 0 failed
make rust-check                              exit 0 (after renaming callee to target for clippy::similar_names)
make prep-pr                                 exit 0
```

## Review follow-up (6797a07554)

Codex P2 on 8a375afdd7 (thread 4851191834), confirmed and fixed. A creator
reached only through a dynamically called wrapper drew W140: no load-time call
resolves to `Setup` in `set cmd Setup; eval $cmd`, and the dynamic-call
fallback asked only whether `New`'s own name occurred beyond its calls.

- `earliest_runs` became `CallGraph { earliest, callers }`. A procedure's
  creation counts when its name, or the name of any procedure that reaches it
  through `callers`, occurs beyond its declarations and resolved calls
  (`reached_unseen`).
- `tcl diag --json --dialect tcl8.6`: w22 gave W140 line 5 and w23 line 6 at
  8a375afdd7; both are clean at 6797a07554, as on tclsh 8.4.20 to 9.1.0.
  w1-w21 keep their lines. 79857da256 (before the PR) was clean on both.
- Two rows in `creator_that_may_run_first_keeps_the_child_2289`; with the fix
  reverted the test fails `left: [5] right: []`.
- The KCS W140 page and name-resolution.md describe the caller case.
- Thread answered (4851603522) and resolved. Codex review of 6797a07554: no findings.

```
cargo test -p tcl-compiler --no-fail-fast    10531 passed, 0 failed
make rust-check                              exit 0 (after renaming callees to calls for clippy::similar_names)
make prep-pr                                 exit 0
```
