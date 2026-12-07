# #2733 first executable-body slice

Reviewed checkout ed7f9de14 and local origin/rust 677fd329b. There is no diff in
the relevant compiler analyser, LSP DB, server or completion source. The
staged report-layer-test.patch asserts a syntax invariant for the exact
screenshot. It does not assert a product failure and has not been run.

1. In compiler parsing/syntax/segment.rs and segmenter.rs, add an internal
   observed variant of the existing local-offset segmentation. Call it in
   the CST-to-segments walk before F5 lookahead merging and shift its output
   by the same base as SegmentedCommand. Supply CST insertion end and written
   word spans. Default to the existing no-observer path. No new lex, parse,
   or line index.
2. In analyser/commands.rs analyse_body and analyser/scope.rs
   record_arg_var_reads / collect_cmd_subst_reads, pass optional provenance
   into the existing substitution segmentation. Activate only when
   dispatch has authorised a source-written standalone braced body and
   the substitution token is from its original segments and word fragments.
   A body_text_in_region length match alone is insufficient because padded
   concat_script_window values also satisfy it. Exclude synthetic list
   bodies and recovered owner words. Keep the parent Cmd inner range,
   child command insertion bounds, literal head span and ordered word
   extents. Nested regions need parent links for lookup after an inner close.
3. Put the compact projection on AnalysisResult. Ordinary event bodies
   are covered by the per_item.rs shell, which defers proc and method
   bodies only. Full analyser ingress covers the existing request fallback.
   Deferred proc and method support would additionally require BodyFragment
   and graft_proc_body rebasing and is outside this slice.
4. In server lib.rs, pair DocumentState with the existing
   db_file_analysis_handle / file_analysis_incremental query. Check
   captured revision, per-URI publication generation, dialect/config
   generation and current Salsa handoff before and after the cancellable
   query. The existing analysis_for takes text but its cache lookup only
   takes the URI, so it cannot prove this pairing. Close/reopen needs the
   generation check even if revision repeats. Check the same currency around
   the existing fresh fallback, which analyses the captured Arc. Reuse
   DocumentState's LineIndex and keep projection out of persisted diagnostics.
5. In tcl-lsp-core/src/completion.rs, pass the recorded literal command head
   and argv[1] prefix to the existing subcommand provider and fuzzy fallback.
   Do not route nested indices through nth_word_on_line for switch/argument
   values. Leave those outside the slice.

## Incomplete body boundary

A missing bracket can still yield a Cmd from the current builder and reach
scope.rs's read pass. Preserve the final insertion point of the original
source region without requiring a written closing bracket.

A missing outer brace requires verifying whether the normal walk already
enters that exact body. Whole-file prepare_document_commands sees the
original root before optional ghost-resegmentation but per_item_setup calls
segment_commands_with_recovery_and_config directly. Both top-level and
body walks can skip is_partial commands before dispatch. Preserve a small
original owner proof during the initial segmentation, before any recovery,
and join it to the existing body pass when present. Proof includes literal
head, positioned binding, registry Body role and exactly covered source
bytes. per_item_setup currently does not populate the positioned bindings.
Derive them from the already produced originals where necessary. Evidence
from repaired spans or a registry spelling is insufficient.

If no existing pass enters the missing-brace region, there is no inner
segmentation to retain. The first possible parse then belongs to a narrowly
gated analyser partial branch. That case needs separate scope and a measured
cost decision. The root observer alone cannot satisfy it, and there is no
reason to add a completion-time parse or label a complete-only slice as
covering EOF.

## Tests before wiring

Use rust/tcl-lsp-server/tests/e2e/completion.rs LSP fixture for the two exact
screenshots at zero-based (7,18) and (8,15). Assert clock subcommand details
for scan and seconds so global fuzzy completion cannot pass. Test first
request after didOpen and repeated request, then remove the bracket and
outer brace in separate incremental edits. Use quoted/astral edit fixture
in quoted-incremental-test-first.patch. Include inert brace text, escaped
bracket and a changed/rebound head. The syntax prerequisites and boundary
tests are independent. Verify no added segmentation for repeated requests
and include an event at EOF of a large fixture and a command-surface edit.
