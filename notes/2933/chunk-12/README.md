# C167 increment dispatch

The [native replay](native-results.jsonl) records 77 file-mode executions. Each of the six `c167-*.tcl` scripts, `classic-incr-after-expr.tcl`, `classic-incr-dispatch.tcl`, `increment-array-keys.tcl`, `increment-model-contexts.tcl` and the [original increment sweep](../../2333/group12/incrm.tcl) ran under Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. The official manifest and both historical manifests were built with `make ensure-tcl-deps`. All processes ran with `LC_ALL=C.UTF-8` and `LANG=C.UTF-8`.

The dispatch witness on Tcl 9.0 and 9.1 prints `-9223372036854775808` for the compiled local scalar immediate. It prints `9223372036854775808` for top-level, array, traced and non-immediate controls. Tcl 8.5–8.6 widen across these paths. On Tcl 8.4, a preceding expression read can change the direct increment result from `-8` to `0` through the held-long path.

The [fresh product baseline](product-baseline.jsonl) is from the fixture-only branch `af81b5d52`, synced to `32922c361`. It records 175 runs through both products. On the exact new fixture, TclVM differs on Tcl 8.4, 9.0 and 9.1 in both file and stdin modes. The standalone interpreter differs on all five current pins in file mode. The TclVM operand-error controls already agree with the corresponding shells. The standalone operand rows expose the validation order and missing `(reading increment)` frame.

The TclVM `INCR_*` stack-operand handlers now pass the `Value` to the existing `Vm::incr_by` owner. The 8.4 integer-first read runs in that owner. The remaining arithmetic tests distinguish the command, local immediate, traced and array paths. In the standalone runtime, `cmd_var::incr_cmd` still checks the current operand before the increment and lacks the operand-read errorInfo frame.

The audit's prior `codex/audit-2933-number-read` ref is absent from GitHub and GitHub returns 422 for `4e5c766bc`. The current branch is [codex/2.2.8-12-2933](https://github.com/bitwisecook/tcl-lsp/tree/codex/2.2.8-12-2933). The runtime work uses S1 `NumberRead` and keeps the existing optimiser witness intact. The C231 rewrite behaviour remains with chunk 04.

Commit `8e8411f48` adds a fail-first file and stdin transcript vector. The exploratory file-mode products differ on TclVM 8.4, 9.0 and 9.1 and on standalone for all five pins once the invalid operand controls are included. The fixture and all ten native expectations are pushed.

Standalone commit `b665a159c` passes all seven exact operand-order and error-frame rows after a fresh rebuild. The complete Tcl 8.5 and 8.6 vectors agree. The Tcl 8.4 held-long and Tcl 9 local-immediate results remain open. [Candidate transcripts](standalone-operand-candidate.jsonl)

TclVM commit `659e595c8` matches the entire increment vector in file and stdin modes across all seven pins. The wider replay matches 90 of 91 runs. The sole difference is the original Tcl 8.6 error-code sweep already tracked as C158. The 89 opcode controls, 16 release-number controls and two parity tests passed. [Candidate transcripts](vm-arithmetic-candidate.jsonl)

The standalone interpreter at `bf533f9b4` matches the exact fixture on all seven pins, and 83 of 84 runs in the wider file-mode replay. Tcl 8.6's original error-code sweep remains C158. The seven increment unit tests and the standalone Tcl shell parity test passed. [Arithmetic transcripts](standalone-arithmetic-candidate.jsonl)

One additional compiled-shape control remains. In [immediate-floor.tcl](immediate-floor.tcl), Tcl 8.4 prints `-8` then `9223372036854775807`. The pre-change VM matches, but the VM candidate prints `-8` then `-1`. Disassembly shows the `[incr n -128]` operand under `puts` reaches `incr` by generic invocation. Tcl 8.4 invokes its non-immediate increment instruction. Confirm the same shape with the CLI from this worktree and preserve the source dispatch when applying `TclPtrIncrVar`'s held-long narrowing. AOT ABI controls for the arithmetic extremes also remain. C231 optimisations stay with chunk 04.
