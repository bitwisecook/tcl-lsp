# C15 and C16 shared ownership

Reviewed ed7f9de14. The staged product patch covers the full imported
screenshot, the qualified spelling, the imported genuine missing read
and both spellings read before the substitution. Archived fresh product
replies locate imported W210 on the entire test invocation, from line 3
through line 11 (zero-based), not on a specific read. The new tests assert
warning names/counts without pinning that imprecise range.

## Why extending the existing boolean would regress C16

- analyser/commands.rs process_command and imported_body_indices already
  walk the imported body's syntax. The missing result binding is in the
  nested substitution, not in import lookup for the normal body walk.
- script_binds.rs binds uses the registry VarWrite and LoopVarList
  descriptors, and follows plain body roles, but never sees a Cmd's
  child command. For the imported Call, ssa.rs braced_word_class can
  call script_binds_name while treating the imported word as undescribed.
  W210 also has the analysis-side imported Test Call handling in
  analyser/diagnostics/dataflow.rs barrier_body_locally_sets. Extending
  the boolean helper would classify the word as locally binding err
  even when the real read occurs before the catch. At SSA position the
  name no longer identifies individual reads.
- The qualified Barrier already independently takes the name-presence
  suppression path (BindingsOrNameReads), losing the early warning.
  Making both call forms share that path would preserve this false
  negative. It also cannot distinguish an output in a catch from an
  output in Tcl data or a write on a different branch.

## Smallest coherent direction

Use the analyser's existing registry-authorised body and substitution
walk as the source of ordered facts, then consume them only at the
opaque Test invocation's W210 boundary. This preserves opaque runtime
lowering and limits scope to Test descriptor ownership.

1. In analyser/commands.rs dispatch_body_arguments, attach a context
   to the original, source-mapped Test body when its resolved descriptor
   owns that argument. Include which phase was selected, preserving
   setup/body/cleanup semantics. Use existing imported body identity.
2. Within that context, analyser/scope.rs collect_cmd_subst_reads
   already has each child segment. An output-write record can use the
   actual resolved child VarWrite effect and source span in that pass;
   do not invoke script_binds again or rescan the document. Capture
   concrete static names only. A body-level ordered fact must bind the
   output on paths reaching the later read, and only after eager
   argument reads have run. For the screenshot the read and catch
   run in the same list-backed foreach iteration, so a statement order
   proof inside that region suffices. A prior iteration cannot seed
   the first, and a conditional/sibling region cannot seed a read
   outside it without a join proof.
3. At analyser/diagnostics/dataflow.rs, share one Test branch between
   qualified Barrier and imported Call. Use the ordered facts to
   distinguish a late covered read from an early or uncovered read.
   Keep the existing generic opaque-body ownership rule for other
   callers. To cover both regressions, this branch must run before
   any Test body read can disappear as Quoted. The existing SSA path
   groups name/host statement and discards ordered read sites, so
   simply adding a later suppression filter or extending script_binds
   is insufficient. Verify exact read anchors once those facts exist.

No fix-only patch is staged. The concrete blocker is threading an
ordered, frame- and region-specific body fact to the diagnostic before
the host-level suppression so both imported and qualified positives
and negatives hold. The current un-ordered boolean has no safe
strengthening that reaches the requested result with the early guard.
