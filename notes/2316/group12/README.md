# #2316 — group 12

Branch claude/great-wozniak-qjg1pn-2316, commit c8d77c52fe on rust
a44291bb28. PR #2820.

`thread::create` / `tpool::create` workers pinned only `set_dialect_profile`.
Fix: `Vm::pinned_context()` captured at spawn, `Vm::inherit_pin()` in one
`worker_vm` shared by both worker kinds (the `Shared::dialect_profile` field
is gone).

Red (the fix reverted, test kept):

```
cargo test -p tcl-vm --lib -- cmd_thread::tests
left:  RuntimeContext { environment: "tcl8.6", release: "8.6", build: Canonical, packages: [("Itcl", "4.2"), ("Tk", "8.6"), ("tcltest", "2.5.11")], overlay_generation: 0 }
right: RuntimeContext { environment: "tcl8.6", release: "8.6", build: Canonical, packages: [("vendor", "2.1")], overlay_generation: 467734 }
```

Green, one Cargo command at a time (per-worktree target, LANG=C.UTF-8):

```
cargo test -p tcl-vm --lib -- cmd_thread::tests     1 passed
cargo test -p tcl-vm --no-fail-fast                 1752 passed, 0 failed
cargo xtask command-backing --check                 OK: all 393 core registry commands
make rust-check                                     exit 0
make prep-pr                                        exit 0
```

## Review follow-up (ff640a094d)

Codex P1 on c8d77c52fe: the unit test calls `worker_vm` directly, so it cannot
catch `thread::create` or `tpool::create` dropping the pin. No script can tell
the two pins apart (see the thread reply), so the new test reads each worker's
pin directly. In test builds `worker_vm` records each worker's stated context
and held identity on `Shared.built`.
`workers_the_commands_spawn_stand_on_their_parents_context` runs
`set t [thread::create]; thread::send $t {}; thread::release $t;
tpool::release [tpool::create -maxworkers 2]` on a parent pinned to a floored,
overlaid tcl8.6 context and checks all three workers against the parent.

Mutants: a profile-only pin in `thread::create`, and separately in
`tpool::create`, each fail the new test (left: overlay 0, default floors). The
direct test passes under both mutants.
