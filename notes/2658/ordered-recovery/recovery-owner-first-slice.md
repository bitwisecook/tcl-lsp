# #2658 C3 recovery-owner first slice

The existing successful program still draws W210 at line 3, column 30 on
the CLI. Pinned Tcl 8.6.18 and 9.0.5 print `7 7`. The staged combined
CLI test is the red acceptance case. The additional test patch applies
after it and protects a mixed early/late read of one name, a getter in
the setter's argument, an other-frame alias and a rebound setter. Both
reference interpreters error on the three new witness files, and the
existing CLI reports W210 on their read line under both profiles. The
archived rebound-setter, rebound-link, protected-body, expansion,
reverse-order and later-unset cases remain controls.

## Existing path to reuse

`analyser/diagnostics/dataflow/same_frame_links.rs::Cells::advance` already
calls `ir_helpers::evaluated_command_substitutions` on the entry prefix
and stops at the first host containing any nested invocation. That host
is the exact place where the successful case loses its proof.

Add an optional exact plain-word observer to that same recovery call.
Use it in place of the unobserved recovery on the first eligible host.
The general command inventories and current caller contracts stay in
place. The observer does not run another analyser, compilation-unit
build, CFG replay, or a second substitution parse.

`ir_helpers::walk_text` already recognises Cmd lexical tokens and obtains
each child command through `tokenise_command_words`. In its existing
`command_words` conversion, retain the short-lived
`CommandTokens::from_segmented` structure while the observer visits the
actual words, before lending the flattened `CommandWord` view to the
old inventory. Associate the original root `WordExpr::source` with the
substitution and project nested sites from the segmenter's existing
coordinate space. Require original `Provenance::Source`, and prove the
exact source spelling before associating a position with a nested word.
`tcl_lexer::word_span_at` and the already retained raw fragments own
delimiter geometry. Convert through `FunctionUnit::abs_span` once.
`CommandWord.text` cannot alone be a source coordinate: it can drop
braces and rewrite variable spelling. In this first slice the existing
child recursion is allowed to contribute proof only when it receives
the verified original spelling. On any mismatch, record incomplete
observation and use the current answer. Root host words other than the
one standalone substitution must carry no substitutions or evaluation
roles, because the current root surface list skips words lacking a bracket.

## Exact facts, without extending SSA

1. Enable only for a source-backed, Deep ordinary root-namespace
   procedure with an entry prefix consisting of exact same-frame scalar
   links. For the first slice, make the proof stop at any intervening
   statement of a different kind. Use the existing `exact_link` and
   `Cells::bind` results, but require the actual literal direct link head
   to be a trusted registry binding, without a rewritten or prefixed
   invocation. Exclude methods, synthetic procedure bodies, namespace
   procedures and unknown or supplied module environments initially.
2. Use already-built command trust, avoiding the cost and imprecision
   of a diagnostic reanalysis. Add a narrow borrow of
   `ModuleProcedures::mutations` (held from
   `CompilationUnit::command_mutations`) to the existing read-before-set
   context. For this slice require `trusts` on every participating head,
   no changed namespace resolution, and no assignment traces. Apply
   this to the direct same-frame link as well as the nested setter and
   container. The positioned document realm alone deliberately misses
   procedure-local replacements. Whole-module trust is conservative
   and can decline for an unrelated mutation. It need not reconstruct a
   source-order binding timeline to fix the exact fixture.
3. Visit source-backed simple scalar reads in lexical Tcl word order.
   Read literal by-name operands using the registry's
   `variable_read_projection` and the same structured invocation words,
   immediately before invocation, after its arguments have substituted.
   If read roles cannot be represented exactly, including an opaque
   frame projection, drop the proof. For child containers the registry's
   Direct `ListOfArgs` route is a complete plain case. Require the
   outer known invocation to have no frame-affecting or script/expr
   roles and no unaccounted reads. Do not assume all registered commands
   are plain. Unsupported compound/array words, nested body or expr
   routes, argument expansion, unresolved names, source recovery and
   conditional/protected execution all drop the complete proof.
4. Emit a bind after the direct writer's own argument and by-name reads.
   Resolve via `resolve_structured_invocation` and
   `ResolvedInvocation::semantics.value.writes_value_word()`. Require
   its two-argument form and exactly one simple scalar literal write
   target, confirmed by the registry's write projection. CellWrite's
   existence semantics bind a scalar on Normal completion. In an
   ordinary eager substitution an error unwinds the host; any later
   sibling variable read implies that normal completion occurred. A
   catch/protected path or an optional/short-circuited writer has no
   such implication. Use `Cells::write` in a temporary replay of only
   the eligible host's pre-state, so alias chasing and cell conflicts
   stay with the current owner. A new unknown, unset, or unsupported
   invocation makes this initial proof incomplete.
5. Return an optional per-host safety result keyed as
   `ReadFacts::at(block, index, name)` already is. The positive proof
   requires at least one actual read of that name and every represented
   read to be bound at its own position. Consume it only to suppress
   the existing W210 after W213's independent branch. Leave W213,
   general existence state, classification, diagnostic range selection
   for retained warnings, and the existing opacity cut for subsequent
   statements unchanged.

This would fix the straight-line root-procedure fixture and identical
registry-described plain forms, with no alternate parser. More general
scopes can retain current diagnostics. A consumer-only patch using the
current flattened observer cannot establish coverage of all reads or
write commitment. The next implementation step is the optional
source-word observation hook in the existing parser walk and a focused
structural test of its Read / Commit ordering. No production patch is
staged because that hook and completion proof are absent in the current
API and cannot be validated by the archived executable. The supplemental
CLI test is formatted and patch dry-run passes.
