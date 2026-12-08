# #2542 — Tcl 9.1 operand widths (group 3 agent)

Owner: group 3 agent. Product branch `claude/beautiful-fermat-1r7ndj` from origin/rust d7c1f7b7.

## Reproduction (fresh origin/rust d7c1f7b7, target/debug/tcl built 2026-12-08 17:40)

`tcl dis --dialect tcl9.1 repro.tcl` (`proc p {} {set a 1; incr a}`) prints the 9.0 encoding:
`push1 0`, `storeScalar1 %v0`, `incrScalar1Imm %v0 +1` at pcs 0/2/14, byte-identical to `--dialect tcl9.0`
(ours-tcl9.0.txt, ours-tcl9.1.txt). tclsh 9.1.0 prints `push 0` / `storeScalar %v0` / `incrScalarImm %v0 +1`
at pcs 0/5/11 (tclsh9.1.txt). Our extra `startCommand` at pc 5 is the separate marker-placement gap (#2490/#2545).

## Archived drafts

The closure commits on `work` (2f0c68b2, e979b915, 850ac5ca, 738313739) are 10452 commits off rust's line
(merge base 8d45024cee) and target `rust/tcl-codegen`, `tcl-bytecode/src/op.rs` and VM files that rust does not
have. Only the skill/capture hunks of e979b915 port as written; the rest was reimplemented on rust's layout.

## Design (rust)

- `tcl_bytecode::OperandEncoding { Narrow, Wide }`, chosen by `OperandEncoding::for_release` from the existing
  `TclVersion::emits_wide_instructions_only` fact; stamped on `FunctionAsm::encoding` (cache VERSION 1 → 2).
- `Op::encoded_size` / `Op::encoded_mnemonic`: layout (`resolve_layout`, `optimise_jumps` — no shortening when
  wide), the disassembler (`format.rs`) and the explorer asm view read the encoding. Opcodes are unchanged; the
  VM executes by instruction index.
- 9.1's disassembler names flag operands (`silent=no|yes`, `clicks|micros|millis|secs`, `singleIdx`, …:
  tclDisassemble.c OPERAND_UNSF1/CLK1/LRPL1); 9.0 prints numbers.
- One owner for the blanked `push ""; pop` width (`CodegenCtx::blanked_push_pop_len`): 3 nops narrow, 6 wide,
  used by the peephole fold, empty loop bodies/ends and empty `for` clauses.

## Regression (red first)

`rust/tcl-cli/tests/compile_verbs.rs::dis_lays_out_each_release_operand_width_as_tclsh_does` compares
`tcl dis --dialect tcl9.0|tcl9.1` of `tests/fixtures/operand_width/bodies.tcl` (18 bodies covering push,
load/store scalar and array, incr scalar/array plain and immediate, append/lappend scalar and array, invoke,
while jumps, global/upvar/unset discarded results) with captured tclsh 9.0.5 / 9.1.0 listings (operands
included). Red on origin/rust: regression-red.txt (9.0 passes, 9.1 fails with the narrow listing).
`dis_blanks_an_empty_for_start_one_nop_per_byte` pins 3 nops (9.0) and 6 nops (9.1).
Green: `cargo test -p tcl-cli --test compile_verbs` → 13 passed.

## Out of scope, recorded as findings

C126 (9.1 AdvanceJumps advances every jump past nops) and C127 (9.1 compiles no empty `for` next clause):
compile-shape.md.
