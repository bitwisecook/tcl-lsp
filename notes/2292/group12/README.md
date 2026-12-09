# #2292 — group 12

Branch claude/great-wozniak-qjg1pn-2292 on rust 19214ec986. commit dec65348bc, PR #2851.

The issue was closed upstream. On rust 19214ec986 the VM still moved the
lookup guard domains (CommandEnvironment, Namespace, UnknownHandling) on no
namespace event except `namespace path`. Neither runtime followed the
`::unknown` binding.

## Fix

Both runtimes move all three domains on:

- `namespace path`, `export`, `unknown` and `delete`;
- an import or forget that binds or removes an imported command;
- a `namespace eval` that creates a namespace.

Each runtime keeps its extra events. Every guard issue and check compares
`::unknown`'s token generation with the last one seen, and moves
UnknownHandling alone when it differs.

- `GuardManager::observe_unknown_binding` (tcl-runtime-api) owns the
  `::unknown` comparison for both runtimes. It started as a per-runtime
  `InterpState` cell, but that pushed tcl-vm's `InterpState::fresh` to 101
  lines and failed clippy's too_many_lines in `make rust-check`. Unit test:
  `a_new_unknown_binding_moves_unknown_handling_alone`.
- VM: `invalidate_lookup_guards` is now called from `ns_unknown_set`,
  `note_namespace_created`, `add_exports`, `clear_exports`, the import
  binding, `forget_imports` and `delete_namespace_token`.
- Runtime: `invalidate_command_environment` is now called from `ns_import`
  and the namespace-creating `namespace eval`.
- The doc comments in guard.rs, rename-alias.md,
  registry-consumer-contracts.md and wasm-native-lowering-plan.md list the
  same events.

## Red

`tests-only.patch` (the test hunks alone) on rust 19214ec986:

```
cargo test -p tcl-vm --lib -- lookup_events_move_the_namespace_and_unknown_handling_domains     FAILED, 21 entries (red-vm.txt)
cargo test --locked --features engine --lib -- lookup_events_move_...  (runtime/rust)          FAILED, 9 entries (red-runtime.txt)
```

## Green

Run one at a time, with a per-worktree target and LANG=C.UTF-8:

```
targeted: both lookup_events tests and both a_shadowing_definition tests ok
cargo test -p tcl-runtime-api           50 passed
cargo test -p tcl-vm --no-fail-fast      1752 passed, 0 failed (before the GuardManager move; rerun pending)
make runtime-rust-test                   1030 passed, 0 failed
cargo xtask command-backing --check      OK: all 393 core registry commands
make rust-check                          exit 0 (after the GuardManager move)
make prep-pr                             exit 0
```

## Performance note (not a finding)

The `::unknown` comparison costs one command lookup per guard issue or check.
The only production caller is the WASM ABI's `tcl_codegen_guard_check`, which
already resolves the intrinsic request through the registry on every call. If
guard checks ever reach a hot interpreter path, the same answer could come
from the command table's define, rename and delete events instead.
