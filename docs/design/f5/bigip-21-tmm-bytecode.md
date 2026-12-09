# BIG-IP 21.1 TMM bytecode: opcode table and resident instruction map

BIG-IP 21.1.0.1 build 0.0.26 adds four instructions to the Tcl 8.4 bytecode table. The live lab capture includes a small rule that emits all four and a larger corpus for checking instruction decoding, source locations, and compiler output. Tcl LSP already represents and executes the four operators internally. The work is to map those operations to the verified TMM encoding and compare the emitted code with the captured fixtures.

## Verified wire format

The x86-64 PADC and VADC release and debug artifacts all contain the same 102 descriptors. Entries `0x00` through `0x61` match upstream Tcl 8.4.19 by position, mnemonic, width, operand types, and declared stack effect. The lab runs the VADC release binary, SHA-256 `c512cab24c2b5430f9b9e29f74b8d051972810d937d6e83a3e129f8e3afb3ada`. Its dispatcher at `0x8c67f3` reads one unsigned opcode byte and routes values above `0x65` to the unrecognized-opcode path. These results establish the opcode inventory for the tested build. The descriptor comparison does not establish behavioral parity for every inherited instruction. [Full descriptor table](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/tmm-opcodes.tsv) · [Machine-readable table and artifact hashes](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/tmm-opcodes.json) · [Upstream Tcl 8.4 instruction table](https://sources.debian.org/src/tcl8.4/8.4.19-2/generic/tclCompile.c/)

An instruction begins with one opcode byte, followed by its inline operands in descriptor order. Operands are signed or unsigned 1- or 4-byte integers. Four-byte operands are big-endian. Signed jump displacements are relative to the opcode's own PC. For example, `02 00 00 01 00` is `push4` with literal index 256. The literal index refers to a slot in the compiled body's literal table. [Upstream Tcl 8.4 encoding macros](https://sources.debian.org/src/tcl8.4/8.4.19-2/generic/tclCompile.h/)

| Byte | TMM mnemonic | Tcl LSP operation | Probe PC |
|---|---|---|---:|
| `0x62` | `contains` | `IRULE_CONTAINS` | 19 |
| `0x63` | `starts_with` | `IRULE_STARTS_WITH` | 29 |
| `0x64` | `ends_with` | `IRULE_ENDS_WITH` | 39 |
| `0x65` | `matches_regex` | `IRULE_MATCHES_REGEX` | 49 |

All four instructions are one byte wide with zero inline operands. They consume two Tcl objects and push an integer Boolean, for a net stack change of −1. In `[..., lhs, rhs]`, the right operand is on top of the stack. For `matches_regex`, `lhs` is the subject and `rhs` is the pattern. The handler passes `TCL_REG_ADVANCED` to Tcl's Henry Spencer engine, and the live probe matched the ARE lookahead `^golden(?=-)-probe$`. The four comparisons each returned `1`. [Probe source](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/opcode-probe.scf) · [Capture manifest](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/manifest.json) · [Tcl regex C API](https://iihm.imag.fr/fberard/ens/ref/TclTk8.4.4/html/TclLib/RegExp.htm)

The probe contains this sequence at PCs 44–49. Literal 0 is the variable name `text`, and literal 11 is the ARE pattern.

```text
44  01 00   push1 0
46  0c      loadScalarStk
47  01 0b   push1 11
49  65      matches_regex
```

## What this answers for profiling

This is the deployed-revision instruction map for the tested build. Each
captured record pairs a resident compiled body with its exact source bytes,
instruction bytes, literal table and command map. The command map gives each
command's PC range and source range. The validator checks that every source
range and branch target is in bounds and that decoding lands on instruction
boundaries. It does not connect live `ltm rule-profiler` records to these PCs.
PERF-3 found that profiler records carry a mnemonic or subject without an
instruction offset. [PERF-3 results](bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08)

## Goldens and validation

- Start with the isolated probe. It exercises every added opcode in one `RULE_INIT` body and supplies exact source bytes, instruction bytes, literal slots, and source-to-PC mappings. [Probe bytecode](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/opcode-probe.jsonl) · [Probe validation](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/probe-validation.json)
- A broader corpus was captured from the same appliance: 259 distinct resident compiled bodies whose source fragments match all 45 exported lab rule names, validated with the same tool. The captured streams contain three `contains` and ten `starts_with` instructions. That corpus stays local until its contents are reviewed for redistribution, so only its hashes are recorded here. [Capture manifest](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/manifest.json)
- Each JSONL record represents one compiled body. Decode `source_hex` and `code_hex` directly to bytes. `literal_hex` preserves the literal-slot order. The command map contains four streams in order: code-start deltas, code lengths, source-start deltas, and source lengths. `command_map_offsets` locates each stream. The validator checks stream lengths, source ranges, instruction boundaries, branch targets, and literal indices. Exception tables and auxiliary data were outside the capture. [Validator](../../../scripts/dev/bigip-probes/lib/fu21/validate_tmm_irule_goldens.py) · [Capture implementation](../../../scripts/dev/bigip-probes/lib/fu21/capture_tmm_irule_bytecode.py)

Run the following from the repository root.

```sh
python3 validate_tmm_irule_goldens.py \
  ../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/tmm-opcodes.json \
  ../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/opcode-probe.scf \
  ../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/opcode-probe.jsonl
```

## Implementation advice for Tcl LSP

1. **Disassembly.** Use a versioned BIG-IP TMM encoding profile with an explicit byte-to-descriptor map. Keep wire IDs independent of the Rust `Op` enum's ordering and display names. Report truncated operands and unknown bytes at their PCs, since advancing past an unrecognized instruction can desynchronize decoding. Add a fixture that checks the four probe PCs, literal references, and command locations. [Tcl LSP bytecode types](../../../rust/tcl-bytecode/src/lib.rs) · [Disassembly formatter](../../../rust/tcl-bytecode/src/format.rs)
2. **Compiler.** Reuse the existing `Op::from_binop` mappings and emit the four native bytes under the BIG-IP encoding profile. Compare decoded instructions, literal values, and control-flow targets against the probe and corpus first. Assert byte-for-byte parity for cases where literal ordering, operand-width selection, and branch layout are verified. Other iRules operator spellings need their own probes before assigning native lowering rules. [Expression codegen](../../../rust/tcl-compiler/src/codegen/expressions.rs) · [VM dispatch](../../../rust/tcl-vm/src/exec.rs)
3. **Profiling.** Attribute measured instruction counts or samples using decoded PCs and the command map. The corpus can validate static counts and source attribution. Elapsed time requires runtime measurements. For `matches_regex`, keep pattern compilation and cached execution distinct when measuring costs.

The captured records provide instruction-stream and source-map goldens. A deployable TMM bytecode artifact would require separate evidence for the loader and runtime metadata.
