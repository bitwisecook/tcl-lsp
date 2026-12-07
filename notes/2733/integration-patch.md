# #2733 completion integration candidate

The first four layers remain unchanged. Apply these afterward.

| Layer | Change | Diff |
| --- | --- | --- |
| 05-original-eof-descent.patch | Terminal original event and Cmd descent, one-closer and both-closer compiler guards | +131 / -18 |
| 06-settled-lsp-integration.patch | Existing Salsa analysis sidecar, settled revision pairing, indexed subcommand dispatch | +163 / -4 |
| 07-repeat-product-test.patch | Repeat the existing screenshot, UTF-16, EOF and command-level product requests | +1 / -0 |

The analyser examines the original terminal declaration before lexer recovery
can replace commands. The registry seam validates the final body slot. The
original source span must reach EOF for a nonempty open brace. The analyser
segments only the body region and then the terminal Cmd region, each once,
with no synthetic closers. Completed event bodies reuse existing segmentation.
A terminal bracket open at the end of an otherwise closed body uses the same
projection.

The DB takes rows out of AnalysisResult before publishing it and attaches
them as an Arc Salsa accumulator of the existing file_analysis_incremental
query. The diagnostic result shape stays the same on each query path. This
does not add a tracked key or a second analyser invocation. The native
completion handler keeps the existing Indexed readiness barrier, so
requests arriving during Pending wait for the same source handoff. For an
eligible open buffer, request-time data comes from one cancellable snapshot:
the normal memoised analysis plus its retained accumulator. The server
checks the live document revision, raw Arc identity, URI generation, source
handle, config handle and analyser/overlay epochs before consuming the result.
If that capture was superseded it exits, avoiding a second heavy walk.
No snapshot survives into an unrelated await.

The fast path is limited to the default iRules command registry, original
event substitutions, and first-argument subcommand completion for a plain
registry ensemble. It declines packed/overlaid registries and documented
rebindings and leaves unsupported syntax on the ordinary route. Known
first-argument requests binary-search the retained projection, convert the
position using the retained document line index, and call the existing
prefix/fuzzy subcommand provider, including a valid empty match set. No
source lexer or signature-help walker is called on that path. The server's
existing bare-CR DocumentState normalisation still copies/normalises raw
bytes when handing out snapshots; this candidate does not remove that
pre-existing work. Cold diagnostics for incomplete input retain their
independent widened recovery analysis. The first uncached completion may
still trigger the normal DB memo; later settled requests reuse it.

The whole sequence was applied in order to an off-tree copy and matched the
staged files. Rustfmt ran on every modified source layer. Cargo, native
LSP replay, cancellation race tests, and work-count measurements have not
run. The resource environment forbade rebuilding, and the existing probe
binary had already failed the freshness guard. No checkout or Git writes.
