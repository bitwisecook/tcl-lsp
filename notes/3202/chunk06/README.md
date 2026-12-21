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
