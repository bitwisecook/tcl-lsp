# #2544 — scope and blocker (group 3, 2026-12-08)

The issue asks for 9.1's `jumpTableNum` handler dispatch in place of 9.0's
`eq`/`jumpFalse` chain. On origin/rust (f4335bdd) there is no compiled `try` to
change: `Lowerer::lower_try` (rust/tcl-compiler/src/lowering/structured.rs)
returns `self.barrier(seg, "try")` whenever `self.target.is_bytecode()`:

```rust
// The bytecode/VM compile path lowers `try` to a runtime-command barrier:
// the backend has no exception-range support, so a structured `try` can't
// be compiled correctly (its handler/finally clauses would be dropped).
if self.target.is_bytecode() {
    return self.barrier(seg, "try");
}
```

So `tcl dis` prints `push "try"; ...; invokeStk` for every release (ours-tcl9.0.txt,
ours-tcl9.1.txt), and the 9.0 chain the issue describes is not ours either.
The value-position `[try … on error …]` inline path
(`emit_try_on_error_inline`, control_flow.rs) exists but is reached only for
one handler shape inside a catch-body dispatcher.

The `work` branch closure commits for #2544 are on the other architecture
(rust/tcl-codegen) and do not port.

## What closing it needs

1. Compile `try` on the bytecode target: exception ranges for the body,
   `pushReturnCode`/`pushReturnOptions`, per-handler dispatch, `trap` prefix
   matching, `-` fallthrough, the `finally` re-raise (`TclCompileTryCmd`,
   `IssueTryClausesInstructions`, `IssueTryClausesFinallyInstructions`,
   `IssueTryFinallyInstructions` in tclCompCmdsSZ.c), for 8.6–9.1.
2. Then the 9.1 dispatch: `jumpTableNum` (9.1 tclCompCmdsSZ.c), with the
   "build a table" decision a registry fact, and no `returnCodeBranch` under 9.1
   (`DEPRECATED_OPCODE`).

Step 1 is a feature: it changes what the VM executes for every `try` (today a
generic invoke of the runtime command) and needs the VM's catch/exception-range
behaviour to hold for the new shapes. That crosses the "stay out of tcl-vm
runtime semantics" line in this group's brief, and the barrier comment records
a deliberate decision. Needs an owner decision: lift the barrier (and who owns
the VM side), or re-scope #2544 to "when `try` compiles".

Status: blocked on that decision; nothing applied.
