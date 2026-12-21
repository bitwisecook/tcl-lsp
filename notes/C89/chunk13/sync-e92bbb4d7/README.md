# #3067 preparation on merged #3212

Checkpoint `e92bbb4d79860f8d6c6e3d981e1f83228b144d95` merges actual
`rust` `00af07f43983b3ff9b339ca98d23cbb5cccb86af` into prior
checkpoint `3f724268fa11be9277f89d309c4414dc5de0cf4a`.
The new tree matches the clean merge preview and retains the same
stable patch ID. #3212 changed the catch emitter in the shared
`control_flow.rs` file, so both local gates were repeated. Both
passed, including all 30 smoke tests.

The checkpoint is pushed to `codex/2.2.8-13-2984-sync`. Fresh TclVM
matched all eleven pinned C89 runs, and both runtimes matched all 60
compiled exception controls. The fresh TclVM also matched all 77
inherited #2958 controls. Five CLI probes were fresh. All 112 TclVM
command-control, 13 standalone error, 23 compiler control-flow and one
typed registry tests passed.

#3067 retains `827453cd3` until its eligible turn after #3065.
Recheck the actual current base at that turn.

- [Rust gate](rust-check.log) and [prep gate](prep-pr.log)
- [C89 replay](pinned.log), [compiled exceptions](compiled-controls.log)
  and [inherited catch and list controls](pinned-2958.log)
- [Fresh CLI probes](fresh-probe.json), [TclVM tests](vm-focused.log),
  [standalone tests](runtime-focused.log),
  [compiler tests](compiler-focused.log) and [registry test](registry-focused.log)
