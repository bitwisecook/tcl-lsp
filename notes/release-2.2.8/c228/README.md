# O129 folds a release-dependent double classification

The [literal witness](literal-double.tcl) prints `0` for `string is double 09` on Tcl 8.5.19 and 8.6.18. The freshly built `tcl opt` on `rust` `d3f6e2d34` rewrites that result to `1` under both corresponding profiles. Tcl 8.4.20, 9.0.5 and 9.1.0 accept `09`. The [signed and padded controls](leading-zero-double.tcl) have the same difference. On both affected Tcl releases the original returns `{0 0 0 0 1}` and the rewrite returns `{1 1 1 0 1}`. The `-failindex` call stays in the program and keeps its original result and index. The [stable controls](stable-double.tcl) match on all 25 profile and interpreter combinations.

The fresh CLI and settled LSP comparisons for the shared classification are in the [C212 product results](../engine-reference/c212/fresh-products.json). The rewrite replay used all five optimiser profiles against each Tcl release and compared stdout, stderr, Tcl completion and result, and exit status. Of 75 comparisons, 55 matched and 20 changed a value on Tcl 8.5 or 8.6. [All rewrite comparisons](rewrites.json) [Binary hashes](../engine-reference/c212/binaries.sha256)

Defer with C212 to the shared numeric read. `tcl-registry::commands::tcl::string_::string_is_double` currently uses Rust's decimal classifier. The VM and standalone command use the shared `tcl-cmd-core::string_is` route, which already rejects these spellings on Tcl 8.5 and 8.6 and has a separate Tcl 8.4 mismatch. The fold needs the release's membership decision and the existing fallback for an unresolved release. The shared route also needs to preserve the fail-index, hexadecimal, range, and whitespace cases recorded in C212.

```sh
"$products/tcl" opt --profile full --dialect "tcl$release" "$fixture"
"$reference_tclsh" "$fixture"
"$reference_tclsh" "$rewritten"
```

## Recheck on c66259ff8

The fresh CLI at `c66259ff8` produces the same 20 mismatches out of 75 original and rewritten executions, using the five optimiser profiles and Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The `literal-double.tcl` witness still changes the first result from `0` to `1` on each of the Tcl 8.5 and 8.6 profiles. This confirms the optimiser symptom for the [shared numeric-read issue #2933](https://github.com/bitwisecook/tcl-lsp/issues/2933).

Verified complete on a fresh `rust` build at `f95c03d899c0422caf9a1f0f64c6c67dec507401` after [PR #3037](https://github.com/bitwisecook/tcl-lsp/pull/3037). O129 preserves `09` in the Tcl 8.5 and 8.6 rewrite controls. [Verification](https://github.com/bitwisecook/tcl-lsp/issues/2933#issuecomment-7740833095)
