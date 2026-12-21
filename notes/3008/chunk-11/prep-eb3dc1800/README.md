# #3216 integration preparation on rust 618ac3d0f

The isolated current-base checkpoint is `eb3dc1800c0e66353b776dbc44a2789cb1d710d7`, with parents `1f10e491931f4c5e802fefa6713a48d7d2006d43` and `618ac3d0f859f8ac98b3b7843ce65d350b04294a`. Its tree is `6101e691e3d116fe7befe8fb4eade869f50bf94d`. The 18:18Z steward decision clears parallel preparation. Publication follows the merge and replay of #3205, #3212 and #3065.

Four conflicts need resolution on this base. Preserve the `NormalisedPath` representation and adopt #3069's standalone `obj::Owned`. The source and info script handlers retain their live arguments and transfer ownership to the interpreter. The standalone parser scopes argument provenance around the landed `dispatch_with_literals` helper. TclVM obtains the package index from the retained script value and preserves the landed release argument to package registration. An independent read-only review found no integration issue and confirmed that #3064's nested replay and the #3216 source fixtures survive. Both parent comparisons passed `git diff --check`. See the [resolution diff](merge-resolution.diff).

## Preparatory verification

Fresh debug products built in an isolated target. The frame receipts use the [published replay commands](../direct-uplevel/README.md#independent-replay) and all eight archived and manifest Tcl shells.

- Literal uplevel matches all 12 native comparisons. [Raw frame replay](direct-uplevel.json)
- The broad source, frame and unknown comparison repeats the published results for all 244 tuples. It matches 238 native tuples exactly. The six documented standalone C107 file-entry stderr differences preserve stdout and exit status. [Raw broad replay](frames.json)
- #3064's nested replay corpus matches all 65 native comparisons across the five manifest releases. [Replay](3009.txt)
- The TclVM package loader fixture matches all 16 file and stdin reference rows. The built-in dict fixture matches all 16 in both engines. [Package replay](package-loader.json) · [Dict replay](dict-ensemble.json)
- All five fresh CLI runs completed and the Tcl oracles succeeded. The 8.4 run repeats the existing non-error diagnostics. The fresh LSP server reports zero settled source-context diagnostics. [CLI](cli.json) · [LSP](lsp.json) · [Product digests](products.sha256)
- Both standalone source-frame tests passed with libtommath. Workspace and standalone formatting checks passed.

The published PR heads stay at `1f10e4919` and `cc02bb57b` while the steward's merge sequence proceeds. This checkpoint supplies conflict-resolution evidence for the eventual eligible sync.

## Argument-location follow-up

Both parents pass the standalone fallback suite with default test-thread settings. The first combined tree aborts on the existing bounded-alias unit test with those settings, although the full suite passes with a larger stack. The follow-up moves argument-location construction into a nonrecursive method. It keeps the original count-based cleanup before releasing the argv, including calls that record no new locations.

The corrected local checkpoint is `d5abf1f018b13e9c9de08ef81ea205ff1c746da5`. It passes all 886 fallback tests with default stack settings. Independent read-only review checked the lifetime of locations across nested calls and suspended coroutines. The [net follow-up diff](argument-locations.diff) records the reviewed result for the eligible sync. [Fallback results](default-fallback.txt) · [Focused test summaries](focused-tests.txt)

Fresh products on the corrected checkpoint repeat the frame and dict outputs of `eb3dc1800` exactly. The frame, dict, CLI and LSP receipts above refer to the corrected checkpoint. The #3064 and package replays used the first checkpoint's TclVM, whose source is identical. The [coroutine witness](coroutine-source.tcl) preserves the first checkpoint's standalone file behavior on the six applicable C Tcl builds. Standalone reports `source 1` on file entry, and TclVM and C Tcl report `eval 0`. All engines report `eval 0` on stdin. The existing file-entry difference remains under the open C106 scope. [Coroutine replay](coroutine-source.json)

The corrected checkpoint passes `cargo xtask command-backing --check` for all 393 core commands. Recheck both local publication gates and pinned controls against the eligible base before updating #3216. [Backing check](command-backing.txt)
