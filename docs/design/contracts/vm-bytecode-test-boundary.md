# VM / bytecode test boundary and identity expectations

Which suite answers which question at the VM boundary, and how to read a
bytecode identity failure across Tcl versions or a disassembly comparison that
looks nondeterministic after a codegen change.

Two different questions live at this boundary, and conflating them is the main
failure mode:

* **Identity** — does our emitted bytecode match C Tcl's for a given snippet
  and version? Checked against captured reference disassembly.
* **Behaviour** — does the VM produce C Tcl's *result*? Checked by the
  execution suites and the differential fuzzer
  ([differential-fuzzing.md](differential-fuzzing.md)).

Identity is version-specific and inherently brittle; behaviour is the contract
that actually matters to a user. Analysis and diagnostics contracts must
depend on neither backend formatting nor C's codegen choices.

## Decision rules / contracts

1. **Bytecode identity checks are version-aware.** 8.4, 8.5, 8.6, and 9.x
   differ, and 8.4 in particular is captured differently (`tcl_traceCompile 2`
   rather than `tcl::unsupported::disassemble`), which is why it has its own
   capture script.
2. **A codegen correctness change updates the expected fixtures explicitly**,
   in the same change, so the diff shows exactly which snippets moved.
3. **Refreshing reference fixtures never mixes intended and unintended
   changes.** Re-capture, then read the diff — a fixture refresh that also
   silently absorbs a regression is how a behavioural break ships green.
4. Fixtures are split by verdict: `matching/` snippets are the ones our
   codegen is expected to reproduce identically, `divergent/` are the ones
   where we deliberately differ. Moving a snippet between them is a stated
   decision.
5. **Diagnostics and analysis contracts do not depend on backend formatting
   quirks.** Where a check needs a semantic fact, it reads the IR/CFG/SSA
   fact, not disassembly text
   ([pipeline-lsp-first.md](pipeline-lsp-first.md)).
6. Which constructs C *chooses* to bytecode-compile versus invoke is internal
   to C; we mirror the observable result, not the codegen decision
   ([compiled-scope-and-name-lowering.md](compiled-scope-and-name-lowering.md)).

### Corpus reconciliation

For [#2545](https://github.com/bitwisecook/tcl-lsp/issues/2545), record the
reference patch version and the compared bytecode body for each corpus
snippet. Validate the observable VM result, error, and completion behavior
against that interpreter. Classify each listing difference as a capture
artifact, a deliberate difference with a stated reason, an identity
regression under the selected patch-version fixture, or a semantic fix.
Keep pending semantic fixes open. An accepted difference in opcode packing
still needs the execution check, and changes intended to reproduce an exact
snippet listing keep their pinned fixture. [Bytecode handover](../../work/issue-sessions/handover/bytecode.md)

### Procedure local-slot controls

Preserve the eight original [#2207](https://github.com/bitwisecook/tcl-lsp/issues/2207)
local-variable-table cases when producing a compiled procedure. Cover
`catch` and `info exists` used as statements, assignments, command operands
and conditions in the reported positions. The live VM compiler, `tcl dis`
and `tcl explore --show asm` use the same local-slot rules. Compare slot
order and compiled operation on each pinned C Tcl patch release. Tcl 8.4
allocates the caught body's slots and has no compiled `info exists` form.
Include a dynamic or rebound command that takes the generic path and
preserves error and destination behavior.

## File-path anchors

- `rust/tcl-bytecode/src/` — the bytecode model (`layout.rs`, `format.rs`).
- `rust/tcl-codegen/src/codegen/` — the emitter.
- `rust/tcl-unit/tests/fixtures/codegen/{matching,divergent}/` — the
  snippet corpus.
- `tests/bytecode_reference/<version>/` — captured reference disassembly.
  **Not checked in** (`.gitignore` excludes it): it is the output directory
  the capture scripts write into, so it exists only on a machine that has run
  them against a real `tclsh`.
- `scripts/capture/bytecode.sh` — capture for 8.5 / 8.6 / 9.0, driving
  `scripts/capture/disasm.tcl`.
- `scripts/capture/bytecode_84.sh` — the 8.4 capture path, driving
  `scripts/capture/disasm_84.tcl`.
- `rust/tcl-vm/src/exec.rs` — the VM's instruction execution.

## Failure modes

- Opcode layout drift causing a fixture mismatch with no semantic breakage
  context to explain it.
- A reference-fixture refresh mixing intended and unintended behaviour changes.
- Cross-version assumptions leaking into a single-version assertion.
- An analysis contract accidentally pinned to disassembly text.

## Test anchors

- `rust/tcl-codegen-it/tests/it_2/codegen_golden.rs`, `codegen.rs`,
  `differential_codegen.rs`, `body_command_dis_oracle.rs`.
- `rust/tcl-vm/tests/` — the execution suites (`language_e2e.rs`, the
  `cmd_*_e2e.rs` family, `command_resolution_conformance.rs`).
- The `bytecode-compare` skill drives a snippet against real tclsh
  disassembly for 8.4–9.0.

## Discoverability

- [Design doc index](../README.md)
- [compiler bytecode boundary](../compiler/bytecode-boundary.md)
- [compiler pipeline overview](../compiler/compiler-pipeline-overview.md)
- [VM opcode coverage](../runtime/tclvm-opcode-status.md)
