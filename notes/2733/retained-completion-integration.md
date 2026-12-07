# #2733 implementation slice

Use the staged observed-offset extraction as the one segmentation seam.
Retain positions while the document is being analysed. Completion against an
already analysed revision does not call the segmenter, lexer, signature-help
region walker, or line-context helper for a supported first argument.

## Parser and analyser changes

1. Use `parsing/syntax/segment.rs::segments_from_tree_observed` and
   `segmenter.rs::segment_commands_with_offset_observed` from the staged
   patch. Add the equivalent optional callback to
   `segmenter::segment_with_source_map`, and its local variant, retaining
   the raw head/final-word spans and insertion ends from the original red
   tree before F5 lookahead, scan-to-next recovery, or ghost insertions.
   Do not create another source map or tokenise the document again.
2. Enable a position collector in the LSP analyser instance only. For the
   complete reporter form, pass source-exact provenance from
   `analyser/commands.rs::dispatch_body_arguments` through
   `dispatch_one_body_argument` into the existing `analyse_body` pass
   when the registry resolves a written standalone body and admits its
   event. Index its original direct Cmd fragments. In
   `scope.rs::record_arg_var_reads` and `collect_cmd_subst_reads`, feed
   the collector from the segmentation already used for nested reads.
   Associate the proof with the original command at the call from
   `analyse_body`. Do not capture repaired clones, even if a repaired
   token's spans happen to cover the same text. Keep ordinary analyser
   read/diagnostic handling unchanged. Same-line, quoted, semicolon and
   multiline direct substitutions use the same owner.
3. Incomplete input already falls from `analyse_per_item_with` into
   `analyse` on `script_is_complete`. The root CST initially has
   `is_partial=false`, and the exact two-line case need not hit the
   three-line recovery split. Even so, dispatch will never enter this
   event's open body, because `irules_event_body_is_valid` deliberately
   requires a closed braced word. Capture this one original EOF body
   before the recovery calls in `state.rs::analyse`, after
   `prepare_document_commands` has established positioned head identity.
   The first extra parse belongs here, not to an LSP request: descend the
   original terminal event word, then the original terminal Cmd fragment
   that reaches EOF, using the same observed offset segmentation as
   the complete form. No invented delimiter, no call to the normal
   diagnostic body walker, and no second parse of the entire document.
   Restrict this extra pass by structural work: only the single source
   terminal declaration/body and its terminal substitution, once each.
   Total new lexer input is at most twice the terminal body length,
   independent of how many bytes precede the event.
4. For step 3 extend the existing declaration shape owner without changing
   normal declaration validity. Extract its private event-argument layout
   from `tcl-registry/src/registry.rs::irules_event_declaration_shape`
   and use it from a new `irules_open_event_body` query. Accept dedicated
   open-final-braced provenance from the original CST, require the same
   known-event check, placement, arity, event trait and registry Body
   slot, and return just the body index, not a validated declaration.
   Do not set a closed-brace flag on a token that is open. Reject a prior
   recovery candidate, inert literal, callback/reference-only argument,
   expanded role or ambiguous positioned binding.
5. The complete fast path in `analyser/per_item.rs::per_item_setup` does
   not establish `head_identities` today. Split the existing
   `segment_commands_with_recovery_and_config` call at its
   `segment_commands_local` and `recover_segmented_commands` seam for
   this opt-in. Reuse its original segments as input to
   `realm::document_realm_bindings_from_segments` and the observer. This
   avoids a duplicate root lexer pass. Existing namespace-body binding
   work can still occur, and needs separate measurement. Keep the new proof
   on the opt-in capture path initially, since populating the analyser's
   general head_identities in the fast path could alter unrelated diagnostics.
   Prefer sharing
   the already-computed positioned realm where an equivalent lifetime and
   registry are proven. Ordinary event bodies are walked in the shell;
   defer proc/method capture in this slice to avoid stale per-item grafts.
6. Retain a sparse sorted list of direct live Substitution spans, with each
   row's child command records and words in flat buffers. The first slice
   needs only nonoverlapping spans from root or event bodies; do not
   publish an outer row's command over a nested Cmd fragment. Use an
   exclusion span for unsupported inner fragments or omit their owning
   command row. Binary-search siblings by start and check the inclusive
   insertion end, then binary-search the inner commands. Byte slices
   remain half-open. The staged resolved syntax tests should assert
   empty/real-closer/open-EOF distinctions and trivia bounds. Keep
   one source-proportional memory budget for captured records, with no
   cut-off based on total document length. Retain numeric spans only,
   with no copied source, nested CST or per-line record.

## Server and completion integration

- In `tcl-lsp-db/src/lib.rs::file_analysis_incremental`, instantiate
  the opt-in collector beside the current analyser builder. Move its
  final position records into a private Salsa accumulator and expose a
  typed accessor akin to `DiagnosticHookUse` retrieval; verify a normal
  result cache hit and accumulator read do not execute the tracked walk
  again. This preserves the documented byte identity of AnalysisResult,
  avoids persisting syntax in diagnostic caches, and avoids a second
  Salsa key. The existing `Backend::analyse_fresh_seed` path can return
  the same sidecar directly when completion needs uncached analysis.
  The background `compute_base_analysis` path has a distinct widened
  recovery analysis for incomplete text. It must publish the same optional
  sidecar if used as the completion source; do not assume its result
  populated `file_analysis_incremental`'s memo. This slice may instead
  rely on the completion DB query for both forms after Salsa is ready.
- Pair the short-lived `db_file_analysis_handle` worker with captured
  `DocumentPublication::salsa_ready()`, `DocumentState::revision`,
  `live_publication_uri_generation`, effective configuration/overlay
  generation, and current SourceFile handle. Re-check after snapshot
  acquisition/worker completion and reject any mismatch/cancellation.
  Reuse this transaction's analysis and sidecar together. During the
  existing uncached completion path analyse the captured, normalised
  Arc with its paired inputs; the same check gates the returned sidecar.
  A cold result eligible for reuse can be attached under that same stamp
  until Salsa catches up, so repeated requests during Pending do not run
  fresh analysis again. Drop it at the existing generation bump.
  No equality scan over the text. Use the existing `DocumentState`
  line index to convert position once.
- In `tcl-lsp-core/src/completion.rs` add a narrow entry dispatching a
  known nested first-argument context to `subcommand_completions` before
  `completions` reaches its physical-line and whole-document context
  passes. Use an authoritative registry head and the first-argument
  prefix sliced from the retained written span. That provider already
  implements prefix/fuzzy matching, library gates and detail strings.
  Return its result, including an empty result, so the old global
  fuzzy path does not claim a mismatched nested subcommand. Redirect
  neither method names nor option/argument lookup to guessed physical
  line indices. Keep the current API as fallback for uncovered syntax,
  with no new fallback parser. Native LSP is the entry under test; the
  LanguageServer completion handler is cfg-disabled on wasm in this
  checkout. Check the wasm host surface separately without forcing a
  native-only newly required API onto it or onto MCP.

## Product acceptance

Use the staged LSP screenshot and unfinished test, then repeat requests
on the same revision. Add a closed → missing bracket → missing brace edit
sequence and an inert brace with the same text. Add a large leading prefix
and a large unrelated suffix where syntax remains complete. Include a
rebound event/inner head, comment and escaped bracket, Unicode before the
cursor, and a quoted actual substitution. Verify scan and seconds with the
registry detail. Instrument segmentation for the test and assert no warm
calls, including no call through the old global fallback for a recognised
subcommand. Measure retained bytes and extra per-revision work independently.

The missing-brace projection requires new partial-editor admission in the
registry and publication-time work for the two nested regions. No code
patch, Cargo run, Git mutation, or checkout edit was performed in this review.

The current checkout's existing server binary failed the probe's freshness
guard on an unrelated newer inline-proc source. The earlier matched product
receipts remain baseline evidence; there is no new product run here.
