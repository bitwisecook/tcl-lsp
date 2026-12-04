# 315 · LSP integration test custody

## Survey

At `e3bdc0ba`, integration coverage is in
`tcl-lsp-core-it`, `tcl-spectcl-it` and the database and server test
hosts. `tcl-spectcl-it/tests/it_3/pack_formatting.rs` crosses the
formatter and pack-loader boundaries. The cold and warm notice geometry
check fits the loader. The notice-to-action check also crosses LSP and
SpecTcl. The Jim roster test can take its owning pack when available.
The old core integration crate owns `tests/conformance` and its
`libtest-mimic` runner. The conformance corpus uses real Tcl and Jim,
the VM, and the Rust runtime.

## Work packages

1. Establish the layer-11 test-only `tcl-lsp-it` host. Move
   pack-formatting, notice-to-action and any roster coverage whose
   required pack is higher than the feature. Keep loader-only checks
   in the loader.
2. Classify old core integration files by feature dependencies. Keep
   a test in the lowest suitable host that already has access to those
   APIs. Move the cross-feature remainder to `tcl-lsp-it`. Preserve
   suite and test identity in the failure comparison.
3. Move `tests/conformance` with its corpus and row names. Rewrite the
   xtask runner, test sharding, ownership and test custody paths,
   relative data lookups and lockfiles.
4. Check that no package depends on `tcl-lsp-it` and that dev edges
   respect the layer ledger. Compare the old and moved suites by failing
   name with all Tcl and Jim oracles and the per-revision engine and
   runtime. Retain tests for public behavior across the extraction.

## State on 3 December 2026

The local integration branch renames the old host to `tcl-lsp-it`, keeps
the conformance target and row names, and moves the SpecTcl formatter and
notice-to-action tests into `spectcl_boundaries`. The loader retains its
cold and warm geometry checks. Per-feature partitioning and the named
outcome comparison remain pending.

## State on 4 December 2026

The cross-feature tests, Tcl evidence corpus and receipt ownership now live in `tcl-lsp-it`. The native test shards and the dedicated conformance runner name the new package. The full suite comparison is pending.

The exact `1a63110b` run completed every native integration target.
All 925 conformance cases retain their prior failure-name set, and the
three pack-boundary cases passed. The broader public core targets add
16 failing names and lose one relative to `fe504447`. Items 574–581
track the new names. The database and server add none against the
same base. [Full comparison](../289/README.md#completed-native-integration-comparison-on-4-december-2026)

The hosted license check caught abbreviated notices under the new
integration crate paths. The moved fixtures and extracted source now
carry the repository's canonical notice. Compared with `2e1941cd`,
the license checker reports 80 inherited failures and zero additional
failing paths.

The required licence notice put the moved minifier test facade one line
over the 2,000-line limit. Its existing `original` module moved into
`minify/original.rs`. The module and test names stay the same.
