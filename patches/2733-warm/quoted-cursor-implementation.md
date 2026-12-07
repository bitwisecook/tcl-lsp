# #2733 warm quoted-command completion implementation map

## Acceptance and staged tests

Start with screenshot-test-first.patch and the quoted-incremental-test-first.patch in this folder. The latter opens an original quoted bracket body immediately, uses UTF-16 ranged edits to remove its three closers and extend the word, and then changes an earlier binding so the containing braced word is inert. It checks the real clock scan item detail and the seconds sibling, so a generic top-level scan cannot pass. Run the existing small-source screenshot patch against the same implementation. The two screenshot points are zero-based (7,18), before the closing bracket, and (8,15), before newline, respectively bytes 134 and 143 of the captured ASCII files. The reported incomplete case puts the caret at the written end and must yield the same subcommand context.

Add one warmed quoted fixture with enough unrelated prefix and suffix to exceed the cold budget. Build the prefix with a fixed repeated harmless command, not seeded or fuzz-shaped test content. Wait for the artifact by a test-only barrier at publication, then complete twice. At the second request require zero cursor lexer bytes and zero realm construction. JSON-RPC timing alone cannot prove a cold miss: read_document already waits for index readiness. Server unit tests should inject a missing artifact and pause at capture while a new edit/pack generation publishes. Schedule the real request without the usual ready wait in both tests. Require either its captured answer or cancellation, and verify that the new request reads the new document.

## Existing work to reuse

Root acquisition is Analyser::prepare_document_commands → segment_with_source_map → build_document → segments_from_document. The existing observer-prerequisite.patch exposes the terminator-derived cursor end and raw red fragment spans in that same segmentation walk. Attach capture before F5 lookahead merging and before both recovery layers. Full analysis already builds a positioned realm from these original root segments. Do not retain all root commands: forward only authorised body anchors and candidate Cmd fragments.

The existing reusable quoted-child parse is scope.rs::record_arg_var_reads → collect_cmd_subst_reads → segment_commands_with_offset_and_config → collect_script_command_reads. The all_tokens stream includes a real Cmd inside a quoted/mixed word and excludes brackets inside a Str; the codegen-oriented/diagnostics argv representatives do not. In particular run_nested_command_diagnostics starts from merged arg tokens, re-parses Esc with top_level_cmd_subst_regions and intentionally interprets some opaque expression spellings. Do not make that second traversal the cursor source.

Thread a single observer from the real walk to the already-existing scope-reader segmentation of a direct Cmd. The original source-geometry carrier is supplied by the top-level and body loops before either repairs its command clone. Keep the existing mutable reads call for semantically recovered tokens. Publish only entries whose original and used fragment are the same proven source token. A low-risk first patch changes recover_stray_close_bracket to return whether it committed the splice (every early return is false, one true at the successful mutation), and uses the existing consumed count for recover_missing_open_brace. This is cheaper than comparing two Vecs. For recover_segmented_commands and ghost replacement, mark source coverage unknown where altered, or initially disable cursor collection for that recovered command stream. The original lenient CST still owns an unfinished fragment when there is no split or repair. The bounded cold path handles incomplete cases whose main analyser did not descend. No callback/list-quoted or synthetic dispatch may set a source origin.

On the regular body path, opt into capture only when a live source token was granted the body slot by the existing registry handler and source bytes have an exact verbatim map. Attach to the one segmentation in commands.rs::analyse_body, after origin is explicitly threaded from its dispatch call. body_text_in_region is useful for diagnostic positioning but its same-length branch also accepts padded concatenation windows. It is not a provenance check. For first slice accept only a single written braced body with matching absolute range, including an unclosed one already admitted by the original role. Full analysis process_command has descriptor_name from positioned head_identities before dispatch_body_arguments. Gate the origin at that point. A proven rebind has empty resolved head. Exclude ReferenceOnly descriptors and synthetic body constructors. Specialized proc/method/lambda/case dispatch can be added in its own existing owner passes. For plain bodies nested inside a bracket, the scope reader resolves static body roles by written name and is insufficient for source-facing eligibility; collect direct child Cmd rows, leave opaque body routes Unknown until that source decision is shared.

## Concrete interfaces

Use an analyser-owned payload rather than a second LSP syntax traversal. Values below are shape sketches, with exact names optional.

    struct OriginalScript {
        source_span: Span,
        capture_parent: Option<RegionId>,
    }
    struct RegionId(u32);
    struct CursorRegion {
        interior: Span,
        parent: Option<RegionId>,
        children: Range<u32>,
        commands: Range<u32>,
    }
    struct CursorCommand {
        head: Span,
        insertion_end: u32,
        words: Range<u32>,
    }
    struct CursorIndex {
        regions: Box<[CursorRegion]>,
        roots: Box<[RegionId]>,
        child_ids: Box<[RegionId]>,
        commands: Box<[CursorCommand]>,
        written_words: Box<[Span]>,
    }
    struct CapturedInvocation<'src> {
        head: &'src str,
        first_argument: Option<&'src str>,
        second_argument: Option<&'src str>,
        active_word: usize,
    }
    enum CursorAnswer<'src> {
        Known(CapturedInvocation<'src>),
        Outside,
        Unknown,
    }

OriginalScript is constructed only by the proven source owners. Do not infer proof from a Token, a span, or an adjacent bracket byte. Keep all geometry in document byte coordinates once output leaves segmentation. Local lexer tokens must be measured against their originating region by the source-only command_substitution_bounds accessor, then shifted once. Reuse the current child input rather than constructing a fresh whole-file SourceMap. Empty [] has start == end, and an unclosed outer fragment ending in an inner ] retains that inner byte. Cursors include the insertion position at end; byte slices exclude it. Token start/inner-end is not raw syntax width. For child-prefix completion parse fallbacks, use nested() config, which changes leading BOM only.

Build rows from the same CST/segments walk using its red word views. Use command_insertion_end rather than a fallback to command_span; the former includes trailing interword whitespace up to EOL or the synthetic EOF. Inside a captured child command the word array can use each word's exact raw span including delimiters, with the owner’s expand-marker semantics. Compare cursor to word ranges by binary search. At a word's end the word remains active until the first separator position is crossed. Between words choose the subsequent word index. At a synthetic EOL the containing region remains active. Distinguish comment/uncovered gaps from a known active command. Plain written heads and args can be borrowed from source via these spans. Do not report a substituted or otherwise undecodable head as a known builtin. Use the existing registry or an exact positioned binding identifier for resolved alias heads. A bounded fallback can handle uncommon head spellings while the first release focuses on exact source heads.

Builder records are grouped by parent then sorted by start as necessary for merged fragments. Child membership can use a separate flat child_ids table so DFS grandchildren do not break contiguity. Trees with no indexed region have the empty representation. Reject overlapping siblings or unknown coverage instead of assuming a gap is semantic inertness. Capture only existing parsed substitutions and use direct active-region parents. A large number of plain commands outside indexed substitutions costs no per-command rows. Charge one shared capacity budget for all four logical tables, including temporary builders and deferred body grafts, plus a hard depth limit. The warm query performs O(depth * log(siblings) + log(commands) + log(words)), borrows source spans, and does no lexer work.

## Snapshot owner and update sequence

1. Add an optional Arc<CursorIndex> to AnalysisResult or a companion product retained by a Salsa accumulator. The minimal initial integration is an optional result field populated only by the LSP database's existing file_analysis_incremental computation, via a fixed Analyser builder option. It is not a caller-controlled Salsa key. Compiler users without a syntax consumer have None. This avoids separate artifact querying and rerunning a tracked function just to read an accumulator. Check result equality and persistence boundaries: do not serialise the cursor index to on-disk diagnostic caches; restored summaries can have None and should take the bounded fallback. If result equality churn proves costly, use the accumulator route and fetch it within the existing computation/worker.
2. Analyse incomplete scripts in their current full fallback path. Ensure fresh_full_analyse preserves the enabled collector but starts empty. Per-item normal mode uses per_item_setup rather than prepare_document_commands, and currently does not populate head_identities. Root live brackets can be projected even there, since their enclosing literal command's binding does not govern substitution. For semantic body capture reuse a compatible positioned realm before marking roots as executable. A fixed collector-only extra document realm pass violates the initial no-new-work contract. Until the same existing realm is available, mark those regions unknown and allow the small bounded fallback. Deferred BodyFragment geometry can be captured in offset-local form then rebased at graft_proc_body/rebase_fragment. Do not accept per-body role eligibility keyed only by body text when an enclosing rename can change it. Match positioned role proof at graft or include environment fingerprint in the existing body analysis product dependency.
3. Attach a published pair in the server document snapshot. A minimal shape is PublishedCursor { source_stamp, analysis: Arc<AnalysisResult> }; the Arc already contains the index. Source_stamp includes current captured URI publication generation, document revision, effective dialect/library/pack identity, sidecar epoch, and analysis normalisation identity. Reuse per-URI generation rather than document revision alone because the latter can restart at zero on reopen. Use an owned stamp captured with DiagJob or the existing index/fresh analysis job. Sources and config may otherwise move independently. Reuse capture/final currency pattern of DeliveryCtx::is_current, but it currently checks only numeric revision for Open. Check URI lifecycle generation and effective inputs too before committing an artifact. DocumentState carries LSP LineIndex and raw bytes; pair artifact with its analysis text normalisation, not a byte-equality scan on every request.
4. Capture/verify comparison with a short-lived Salsa snapshot. SourceFile.text is a String, so pointer comparison against DocumentState.text is invalid; the latter is Arc and bare-CR normalisation may allocate on read. Add a publication stamp at the existing DB text+dialect mutation, or prove that the captured publication generation and Salsa-ready source were read as one unit and unchanged after acquiring the read snapshot. The current separate analysis_for(uri) can race a newer edit, so merely storing an index in AnalysisResult does not fix that. Record config stamps using existing config reads, including spec_pack_key. Clear PublishedCursor on bump_analysis_generation, didClose, and semantic environment changes. No need to hold a DB snapshot across awaits.
5. The completion request reads the paired snapshot once. Resolve UTF-16 against its existing LSP LineIndex, then compute Known/Outside/Unknown once. Both normal and fuzzy lookup share it. A warm Known must bypass command_context_on_line and signature help's full realm walker. Preserve the actual first and second argument words for nested options; where the port is intentionally partial, decline old physical-line option/value lookup. Core gets a pure synthetic-free API that accepts source+cursor artifact instead of calling an LSP-only singleton. Native and WASM server share the backend. MCP can call the bounded artifact-free route until its existing fresh analysis opts in.
6. On missing/stale/over-budget artifact, call the already-staged small, bounded cursor path with the exact captured source and effective registry. Cold and updated versions of both reporter screenshots must therefore still produce seconds with the correct scan detail. For large cold documents take conservative fallback until the existing background run publishes. Do not start a new full parse for a large request. For first implementation an edit invalidates all prior rows. A later one-frontier optimization can preserve strictly unchanged ancestor evidence and use the owner to replay only the changed word/tail, but only after revision/graft tests pass. No stale artifacts remain eligible based on equal spans, text width, or unchanged URI.

The staged compiler observer, prior bounded-completion patch, and additional edit test are separate candidates. No complete publication or parser integration has yet been applied or built.
