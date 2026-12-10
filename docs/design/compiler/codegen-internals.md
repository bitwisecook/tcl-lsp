# Bytecode code-generation internals

This note describes the current Rust bytecode emitter. The public compiler
front end produces a `CompilationUnit`; bytecode consumers use the emitter in
`rust/tcl-compiler/src/codegen/` and the artefact types in `rust/tcl-bytecode/`.

## Pipeline

1. `rust/tcl-compiler/src/codegen/emitter/generate.rs` drives module and
   function emission from the retained CFG/SSA facts.
2. `emitter/ordering.rs` linearises reachable CFG blocks and handles the
   loop-specific ordering required by the bytecode layout.
3. `statements.rs`, `expressions.rs`, `values.rs`, and `control_flow.rs` lower
   statements, expressions, values, and terminators through `CodegenCtx`.
4. `emitter/terminator.rs`, `loop_blocks.rs`, and `try_blocks.rs` emit branch,
   loop, and exception-region structure.
5. `tcl-bytecode::layout::resolve_layout` resolves symbolic labels and jump
   offsets. The resulting `FunctionAsm` retains instructions, literals, local
   variables, source spans, and error regions.
   Instruction sizes follow the target release's `OperandEncoding`
   (`OperandEncoding::for_release`, from
   `TclVersion::emits_wide_instructions_only`). Tcl 9.1 emits only the
   four-byte operand forms, so a `Wide` layout sizes `push1`, `jump1`,
   `incrScalar1Imm` and the other one-byte forms as 9.1's `push`, `jump` and
   `incrScalarImm`. It shortens no jump, and the push/pop fold blanks six
   `nop`s rather than three. The encoding is stamped on the `FunctionAsm`.
   The disassembler (`format.rs`) and the explorer's asm view read it for
   each instruction's name, size and 9.1's named flag operands (`silent=no`,
   `millis`, `singleIdx`). The opcodes themselves are unchanged, and the VM
   executes by instruction index.
6. `rust/tcl-compiler/src/codegen/peephole.rs` applies bytecode-local rewrites
   after emission. Formatting and disassembly are provided by
   `rust/tcl-bytecode/src/format.rs`.

`CodegenCtx` owns the `LocalVarTable`, literal table, source-span context, and
the instruction buffer. It records labels symbolically until the shared
layout pass can compute final offsets. Synthetic instructions may have no
source span; this is represented explicitly rather than guessed from nearby
source.

### Grammar facts

`CodegenCtx` carries **one** `LexerGrammar` (`expr_grammar`), resolved once
in `codegen_module` from the unit's dialect name through
`grammar_of_dialect_name`, and every grammar fact it reads — `numbers`
(`NumberSyntax`), `escapes` (`EscapeSyntax`), `braced_var`
(`BracedVarStyle`), and the grammar `parse_compile_expr` re-parses
expression text under — is a field of that one value. They exist because
codegen decodes text — literal words, normalised word spellings, expression
source — and the grammar that text obeys is dialect-dependent. That they are
one value is the invariant: numerals and re-parsed `expr` text resolved under
two grammars disagree about `010` for `tk` inside a single compile. See
[dialect-profile-model.md](../registry/dialect-profile-model.md) §2.5 for how the name
reaches codegen and why it is the document's own.

**Scope, stated deliberately.** The grammar codegen *decodes under* is the
document's resolved dialect today — a JimTcl unit's literals, escapes and
word splitting are read as Jim wrote them. What codegen *emits*, and what the
bytecode VM and `runtime/rust` execute, is **Tcl 9 semantics only**: the
projected profile a non-Tcl dialect resolves to carries
`vm_runtime_version = V9_0`; Jim's `$(…)` lowers to the same `AssignExpr`
a bracketed `expr` does in `set` and `return` (so the emitted bytecode is
Tcl 9's expression evaluation of the body) and stays an opaque dynamic word
elsewhere; and Jim's own list, dict and `expr` semantics are not modelled
by any pass. That is the intended state, not an omission: the backends
target Tcl 9. Codegen consumes only the point-derived grammar and profile,
never a dialect name or a per-consumer table, so a future dialect-keyed
backend has one value to key on.

`braced_var` resolves where a `${…}` variable name ends: `Tcl_ParseVarName`
took the *first* close brace through 8.6 and balances nested braces from 9.0.
The rule matters at codegen time because of the **normalised-word round
trip**: the segmenter re-spells a `Var` token as source-like text and codegen
decodes that spelling back, so encoder and decoder must agree about the
release. The invariant is that every consumer resolves the form through the
single shared owner, `tcl_lexer::braced_var_name_end`, rather than scanning
for `}` itself — two decoders applying two releases' rules to one encoding
give answers inverted at both 8.x and 9.x, not merely wrong. Consumers code
against its `BracedVarEnd` enum so `Unterminated` stays an explicit outcome.

CFG lowering runs *before* the target release reaches codegen and so has no
dialect in hand. Where it must classify a `${…}` word anyway — the `switch`
subject fast path — it accepts under the permissive rule; see the header
comment on `cfg_lower::switch_subject_operand` for the program that proves
abstaining and pinning are both wrong there.

### Command substitutions compiled in place

C compiles a command in a `[…]` word with the command's own compiler. This
emitter does so in three positions, each keyed on the registry's
`InlineCodegenHookId`, never on a command name:

- An assigned value (`set r [catch …]`) goes through the full inline
  dispatcher.
- A whole-word condition operand (`if {[catch …]}`, `if {[info exists v]}`)
  compiles in place when it is a `catch` the inline emitter takes, or, in a
  procedure, an `info exists` of a local scalar
  (`whole_cmd_subst_in_place_hook`). The operand is a slice of the condition
  as written, so its own words feed the local-name rules. Every other operand
  keeps the run-time substitution. A loop whose condition is a command
  substitution is not among them: the CFG keeps it frozen, so the whole
  `while` or `for` is a generic call and C's slots for its condition and body
  are not reserved.
- A command argument (`puts [catch …]`) compiles such a `catch` in place. Other
  arguments keep the generic `INVOKE`, apart from the source-aware
  introspection forms.

The locals a procedure's table holds follow C's order. A catch numbers its
result variable, then its options variable, then the locals of its body
(`catch {set q $x} m o` gives `x m o q`). A word substituted at run time
reserves the locals of the script between its brackets. The `tcl dis` test
`dis_gives_catch_and_info_exists_the_slots_c_gives_them` checks the slot
tables against each pinned tclsh's `tcl::unsupported::disassemble` (#2207).

## Boundaries

The bytecode VM executes the resulting `ModuleAsm`; it does not select a
compiler backend. Tcl command semantics remain registry-owned, and generic
invocation is emitted when a command shape has no safe bytecode hook. WASM is a
separate target under `rust/tcl-compiler/src/codegen/wasm/` and has its sole
public entry point in `compile_wasm`.

## Related

- [Code-generation module map](codegen-module-map.md)
- [Bytecode boundary](bytecode-boundary.md)
- [Compiler pipeline overview](compiler-pipeline-overview.md)
