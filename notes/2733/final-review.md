# #2733 staged implementation review

Apply 08-review-work-and-rebinding.patch after the first seven layers.
It addresses two likely Clippy line-count failures in `analyse_body` and
the server's `completion` handler by extracting the existing body dispatch
tail and the settled-analysis transaction. Otherwise Rustfmt and static
API checks found no definite compile error. Cargo, type checking, Clippy and
the new regression tests remain unrun.

The plain built-in fast path now rejects static deletion using the existing
`destroyed_commands` map. `rename OLD {}` deliberately does not populate
`rename_offsets`; the original candidate missed that case. Unresolved
dynamic renames already widen `has_dynamic_providers`, which the fast path
rejects. Membership in the canonical root `all_procs` map is sufficient:
the old query was used only for an existence check and, when duplicate
declarations exist, could walk every proc and class scope. Do not rely on
lexical ordering for a deferred event, since a later load-time declaration,
or a previously executed handler, can still have changed dispatch. A
source-owned command spelling remains required. Namespace paths and explicit
stubs now also defer to ordinary completion. Nested namespace bodies never
enter the indexed top-level event path. Rebindings in external scripts are
still outside these document-local facts; this patch does not establish
runtime command identity across units.

The actual-product tests pin the legacy fallback for literal deletion
through `eval {rename clock {}}` and an unqualified user `proc clock`.
Both archived local protocol probes return 19 ordinary choices with the
global `scan` entry marked `built-in`, and no `seconds`. The probe
binary is older than current unrelated source; these are baseline
receipts, not a fresh build of the candidate.

## Work and retained memory

- A warm known event completion bypasses the workspace read lock, workspace
  enumeration, and whole-document completion helpers. It clones a workspace
  handle before dispatch, but never locks or queries its contents. It takes
  the existing Salsa snapshot, performs currency checks, reads the memo and
  sidecar, converts UTF-16 against the existing line index and binary-searches
  source spans. UTF-16 conversion still visits the prefix of the containing
  line; bare-CR snapshots retain their pre-existing source-normalisation
  scan and copy.
- The current per-item analysis opt-in adds a positioned realm walk over all
  original root segments. It does not lex the root again, but namespace
  bodies traversed by that realm owner can be resegmented. This is a cold
  per-revision cost and the largest structural cost to measure. The full
  analyser already owns its positioned realm. The normal syntax builder's
  duplicate SourceMap creation predates this patch.
- The capture uses borrowed red child iterators, not a second temporary
  Vec of fragment tokens. A cheap Cmd presence check skips equality of
  already-cloned segments when a body command has no Cmd. The equality can
  still compare growing text/token tables for candidate host commands.
  The inherited command-recovery clone is unchanged. The event registry
  now uses the analyser's existing shared cache at added call sites.
- Retention is bounded by supported command rows and a small accumulator
  handle. The 64-entry file memo may retain rows for multiple files and
  in-flight requests hold Arc references. Converting the Vec into an Arc
  slice can transiently allocate/copy the row array; it does not hold
  source strings, token trees or entire document line indexes. The Salsa
  accumulator accessor can allocate its short reference list. No new
  parser/lexer work is needed to fetch the warm projection.

The new deterministic DB test uses the existing `TclDatabase::with_event_logger`
API. For the closed input and then for a text edit removing both closers,
it asserts one `file_analysis_incremental` execution for the analysis
and sidecar combined. An identical repeated request must have zero
`WillExecute` events and reuse both Arcs. It does not count lexer
invocations from non-Salsa code, which the fast-path call graph excludes
directly. The product tests still verify repeated identical results.

The review layer was formatted and dry-applied against the off-tree
integration stage. No checkout, Cargo, Git, or network writes.
