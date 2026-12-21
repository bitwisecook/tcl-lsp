# #3067 preparation on merged #3212

Checkpoint `e92bbb4d79860f8d6c6e3d981e1f83228b144d95` merges actual
`rust` `00af07f43983b3ff9b339ca98d23cbb5cccb86af` into prior
checkpoint `3f724268fa11be9277f89d309c4414dc5de0cf4a`.
The new tree matches the clean merge preview and retains the same
stable patch ID. #3212 changed the catch emitter in the shared
`control_flow.rs` file, so both local gates were repeated. Both
passed, including all 30 smoke tests.

The checkpoint is pushed to `codex/2.2.8-13-2984-sync`. The fresh
replay is running. #3067 retains `827453cd3` until its eligible
turn after #3065. Recheck the actual current base at that turn.

[make rust-check](rust-check.log) · [make prep-pr](prep-pr.log)
