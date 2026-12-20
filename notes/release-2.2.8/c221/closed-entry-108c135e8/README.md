# C221 closed-entry checkpoint 108c135e8

The shared compiler selector authorizes the host to read the sole distinct
peer of an admitted workspace entry. Both CLI and LSP identify that peer
by an exact absolute source operand. Compiler proof still checks the two
scripts before trusting any command bindings. A third admitted file may
enter through opaque runtime dispatch, so the workspace withdraws the
certificate. This scope concerns the admitted workspace and current disk
observations. The ordinary workspace index keeps its source edges for
navigation.

Fail-first `818fc721d` extends both reporter tests. The CLI test fails at
the alias driver. The settled LSP test fails waiting for quiet diagnostics.
The [exact old editor replay](../repros/inherited-substitution/exact-15aaff049/)
independently shows the W220 content at 1:15. Chunk 03 reproduced both
CLI warnings at `78c3e0c04` on all five dialects.
[Old exact CLI evidence](https://github.com/bitwisecook/tcl-lsp/tree/508781d2d/notes/2953/chunk03)

A fresh isolated workspace build of `108c135e8` matches all 45 native
rows and 65 fresh CLI and settled LSP diagnostic rows from the
[portable runner](../workspace-replay.py). A second fresh CLI probe names
the driver and entry as input files together. That batch also matches
30/30. All five ordinary positive rows retain one W220 in each product.
Direct, substituted, procedure, alias and stored-script entry cases each
produce zero settled LSP diagnostics for the first store and pass the
batch CLI check. The relative, immediate-rebinding and delayed-rebinding
single-input controls continue to suppress W220.

Both focused reporter regressions pass. The CLI test uses the freshly
rebuilt test and CLI binaries. The LSP harness is unchanged from the
fail-first commit and is pointed at the fresh `108c135e8` server through
its nextest binary-path interface. It verifies the library's unsaved and
watched disk changes, plus the admission and removal of the incoming
drivers. Exact integration gates and the clean merged replay still follow.
Chunk 03 owns the integration PR and merge.

The pinned optimiser controls match 225 of 225 native comparisons across
the original, workspace, frame compatibility, and source re-entry fixtures.
[Optimiser outcomes](optimiser-replay.log)

[Portable results](workspace.tsv) · [CLI batch results](cli-batch.tsv)
