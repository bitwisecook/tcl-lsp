# C221 command binding and W220 candidate receipt

The chunk 01 branch is `codex/2.2.8-01-2953`. Chunk 03 integrates the product regression, gates and replay in the single PR for #2953.

- `c87b3547b` failed the command-binding regression on `source lib.tcl`. The two lowered stores were both treated as trusted.
- `9c1b6de36` passes the same regression. Direct, substituted and aliased `source` and native `load` mark both procedure stores as possibly rebound. A procedure shadowing `source`, a package-only load and no load retain their previous results. The positioned invocation replay carries the new fact into the existing CFG binding-site projection.
- `b53aca445` failed the W220 regression on the unread source. The CLI/LSP analyser emitted a dead-store hint even though the store's resolved command might itself have side effects.
- `7659aabf1` passed all 27 W220 unit tests, including the package-only and no-source positive controls. W220 now reads the same `rebound_command_bindings` site fact as O126.
- `make codegen` and `cargo xtask registry-axes` passed on `9c1b6de36` without generating changes. The SpecTcl reference check passed in regeneration mode. Its one-line trait entry is in `c465226ca`.

## Reproducing the compiler checks

From a worktree with the project's normal local dependencies:

```sh
source scripts/dev/agent-build-env.sh
cargo test --locked -p tcl-compiler --lib external_file_execution_changes_the_binding_at_procedure_entry
cargo test --locked -p tcl-compiler --lib w220
cargo test --locked -p tcl-spec-studio --test reference_doc
```

## Relative workspace source control

The workspace index links a relative source path against the document directory. Tcl evaluates the same path against its runtime working directory. A successful index lookup alone cannot establish that the indexed library is the runtime target.

```sh
cd repros/rebound
tclsh "$PWD/../control/main.tcl"
```

With that working directory, even though the entry script is the ordinary-library control, Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all print `1`, `2`, `2` on separate lines. The workspace precision decision is tracked in Q00.13.
