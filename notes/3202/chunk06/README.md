# Independent #3205 class-factory replay

This replay is available for the actual post-RC merge of #3205. It checks whether the native Tcl script creates `::W` and whether a fresh LSP server outlines that class. The five factory prefixes cover an unvisited procedure declaration in a TclOO definition body, a single superclass declaration, a superclass and method, a mixed list of abbreviated and wrapped stock members, and a superclass declaration that errors before the next statement.

The baseline server was freshly probed on the earlier clean `rust` merge `8b5d92673c073bad4fc6ead95230e2b6c70befc9`. Native Tcl 8.6.18, 9.0.5 and 9.1.0 create the class in all nine valid controls and stop before the factory in all six error controls. The baseline server omits all nine valid classes and all six unreachable classes. These comparisons establish that the runner detects the class-symbol gap before #3205. The #3205 owner replay uses the same five categories. [Chunk 01 replay](../chunk01/definition-suffix-5dd05f812.tsv)

```sh
python3 notes/3202/chunk06/replay.py \
  --checkout /path/to/clean/checkout \
  --server /path/to/clean/checkout/target/debug/tcl-lsp-server \
  --tcl-bin /path/to/pinned/tcl/bin \
  --output /path/to/output.json
```

The runner keeps each fixture in a separate directory and calls `tcl_probe.py lsp symbols --require-fresh`. The result contains the pinned interpreter outcome and the full symbol response for each row.

The same 15-row fail-first check on fresh final-release-baseline `033572f50c298ed5e0fb90f63aa8b43221aa874e` agrees with the earlier baseline. The nine native-success cases have no manufactured class symbol, and all six error cases keep the class absent. The server digest matches the [independent C240 release-baseline build](../../2994/chunk06/release-guard-033572f50/README.md), which passed all 98 C240 product and release-profile checks. [F3 results on the final release baseline](baseline-033572f50.json.gz)

## Independent checkpoint replay

Checkpoint `c7f043702b74050424ed603854a047b7a80977a8` contains the #3205 conflict resolution on `033572f50`. A clean detached worktree built the server with `cargo build --locked -p tcl-lsp-server` into an empty target. The fresh server matched all 15 native factory-symbol checks. It restored the nine valid symbols absent on the baseline while preserving the six expected omissions. The same server emitted no W123 on the original C240 namespace-path witness in three settled LSP checks on Tcl 8.6, 9.0 and 9.1 profiles.

The server SHA-256 is `b5d7f585f2d572c9e840229f6d3648b39d355b320d8ead540f421c5969f3de2e`. Both probes required fresh binaries. The full C240 and F3 matrices will run again after the actual #3205 merge under A00.55. [Factory symbols](candidate-c7f043702.json.gz) · [Original C240 diagnostics](candidate-c7f043702-C240.json.gz)

### Supplemental checkpoint prep gate

An independent `make prep-pr` passed on detached exact `c7f043702b74050424ed603854a047b7a80977a8`. The clean worktree used its own Cargo target and `CARGO_PROFILE_TEST_DEBUG=0` after chunk 01's smoke link ran out of space. The first supplemental attempt stopped during Python formatting because uv's default tool directory was read-only. The retry used workspace npm, uv cache and tool, Playwright and XDG directories. Formatting, code generation, lint, type checks, installer tests and all 30 Rust smoke tests passed. The command exited zero and `git diff --exit-code` confirmed no tracked changes. [Full gate log](prep-pr-c7f043702.log.gz)

The CLI and server from the passing smoke build also passed the complete 50 CLI and 42 LSP C240 comparisons with fresh probes on exact checkpoint `c7f043702`. [Complete candidate C240 replay](candidate-c7f043702-C240-full.json.gz)

The independent analyser suite on the same checkpoint passed 553/553 tests. The first run passed but omitted optional native witnesses. The recorded rerun put the five pinned Tcl executables on `PATH`, set `TCL_LSP_REQUIRE_TCLSH=1`, and passed with no native skips. [Analyser log](analyser-c7f043702-pinned.log)

## Independent eligible-head replay

The published #3205 head `d597f1964c7e510e7f99d248f5e98e5a513d50e7` puts the same repair on `618ac3d0f859f8ac98b3b7843ce65d350b04294a`. A separate clean detached build of that exact head passed 15/15 factory-symbol comparisons, 50/50 CLI W123 profile checks and 42/42 settled diagnostics, hover and completion comparisons. Tcl pins and fresh-product checks are embedded in the results. [F3 results](eligible-d597f1964-F3.json.gz) · [C240 results](eligible-d597f1964-C240.json.gz)

The CLI SHA-256 is `07573eee6eba2cfdc3ed2b04a6b694acd7cc23c218f946c1dfbcf8114bde4198`; the server SHA-256 is `b9fea131a50ad0caa83d22845d32ffffab4dd25571c4f0d35be970f3ffff7585`. This is candidate evidence. A00.55 requires the clean replay on the actual merge.
