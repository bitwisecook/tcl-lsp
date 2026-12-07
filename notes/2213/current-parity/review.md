# #2213 scope review (read-only)

## Tracking and freshness

- Live GitHub read on 2026-12-07: #2213 is **open**, `reopened`, labels `bug`, `tclvm`; last updated 2026-12-06. Its body is the original report: the standalone runtime had a second local version grammar, Tcl 9 `package vcompare 1+x 1` diverged, Tcl 8 accepted Tcl 9 suffixes, and malformed provide/ifneeded/requirements were affected. It explicitly frames callback protocol as part of #2189.
- The sole comment says fixed in #2198 at `7d117b0` and that broader package residuals remain in #2189. No status/label/issue mutation performed.
- Local checkout is dirty for the parent’s active #2763 work. `HEAD` is `677fd329b` (PR #2761), while read-only `origin/rust` is `197a9fb28` (merged PR #2765 / C78). Source assessment below uses `origin/rust`; no Cargo was run. `/tmp/tcl-since-225/2213/{frozen-vm-red.log,*.standalone.out}` are Dec 6 **pre-C78** red/stale callback receipts and are not evidence of current behavior.

## Original acceptance scope against origin/rust

No unresolved version-grammar acceptance case from the original #2213 body was found in current source:

- Both adapters route version validity, requirement validation, comparison, satisfaction/exact matching, and candidate selection through `tcl-dialect` release-aware helpers. The shared public implementations are in `rust/tcl-dialect/src/version.rs` (`validate_version_for` line 1408, `validate_requirement_for` 1419, `compare_versions_for` 1509, `version_satisfies_for` 1571, `version_matches_exact_for` 1583, `select_package_version_for` 1745). `runtime/rust/src/cmd_package.rs` uses those helpers for `provide`, `ifneeded`, `require`/`present`, `vcompare`/`vsatisfies`, and provider selection. `rust/tcl-vm/src/cmd_package.rs` does likewise.
- Tcl 9 `1.2+x` compares equal to `1.2`; native runtime test `package_versions_use_the_pinned_shared_release_policy` checks that, and VM unit test `package_commands_apply_the_pinned_plus_suffix_policy` checks `1.2+platform` versus `1.2` returning `0`.
- Tcl 8.6 rejects `+` suffixes in `provide`, `ifneeded`, `vsatisfies`, `vcompare`, `require`, and `present`; native test above asserts `TCL VALUE VERSION`. VM unit test rejects suffixes in `provide` and `ifneeded`; `package_diagnostics_e2e.rs::structured_package_error_codes_begin_at_tcl_eight_six` covers malformed `require x.y`, `provide 1.x`, `ifneeded 1.x`, and `vcompare a 1` across releases. `version_range_diagnostic_per_release` covers malformed range error/message by release. `builtins_e2e.rs::package_version_arguments_match_tcl_validation_and_conflicts` has product-level malformed provide/ifneeded/require/vcompare/vsatisfies and equivalent-provide conflict cases.
- Raw spelling for a provided version is preserved when an equivalent version is provided again: both native and VM tests exercise `provide Stable 2.3`, then `provide Stable 2.3.0`, and assert final `package provide Stable` remains `2.3`.

## #2189 boundary: unknown callback protocol and duplicate ifneeded aliases

C78/#2765 adds the shared `for_each_package_unknown_requirement` owner and release-specific callback argument tests/docs. The pre-C78 red logs show exact divergences (8.4's empty word and `-exact`, 8.5+ default `0-`, exact range spelling, quoting, and callback error frame); do not reuse those old standalone outputs as a post-merge check. This callback behavior is #2189, not the original #2213 version grammar.

A fresh read-only Tcl 9.0.5 oracle control is saved as `raw-version-control.tcl` (stdout: `1.2+x 0 0 {}` and `1.0 {set ::second two} {set ::second two}`). It confirms equal `package provide` spellings retain the first provided spelling. It also confirms `package ifneeded` registrations at equivalent spellings `1.0` and `1.0.0` replace one entry while retaining the first spelling (`package versions` returns `1.0`; queries through both spellings return the replacement script). Current adapters key ifneeded entries by raw spelling, so their representation/`package versions` exposure may differ. That raw equivalent-key identity/order case belongs to the broader #2189/C83 discovery work rather than #2213's parser/validation acceptance; it should not be silently counted as solved by the shared parser. This receipt does not run current product code for that case.

## Verdict

The original grammar/validation task appears implemented in `origin/rust`; the issue's open state is stale relative to its sole resolution comment, or needs a tracking-only decision by the owner. The one identified unresolved behavior is equivalent raw `ifneeded` key identity/replacement and enumeration, explicitly in the #2189 discovery umbrella. No freshness claim is made for a current built binary or test run; no Cargo was run.

## Executable four-product parity fixture

`parity-matrix.tcl` is a shell-neutral Tcl script that prints `{case status result errorCode}`. Run it unchanged through each consumer adapter with Tcl 8.6 and 9.0 selected (four adapter/version combinations). C oracle outputs are `C-8.6.out` and `C-9.0.out`; stderr files are empty and both oracle exit statuses were 0. These C pins are the available 8.6.18 and 9.0.5 interpreter wrappers.

Matrix groups and expected behavior:

| Group | Tcl 8.6 | Tcl 9.0 |
| --- | --- | --- |
| `vcompare_suffix`, `provide_suffix`, `ifneeded_suffix`, `require_suffix` | `+` suffix rejected; `TCL VALUE VERSION` for syntax errors | suffix accepted; `vcompare` is 0; absent require reaches `TCL PACKAGE UNFOUND` |
| malformed `provide 1.x`, `ifneeded 1.x`, `require x.y` | same `TCL VALUE VERSION` error | same `TCL VALUE VERSION` error |
| malformed requirement range `1-2-3` | `expected versionMin-versionMax`, `TCL VALUE VERSIONRANGE` | same |
| provide `1.2`; exact require `1.2.0`; then provide `1.2.0` | success returns/preserves `1.2` | same |
| provide `1.2+x`; exact require `1.2+y` | each suffix rejected | exact require succeeds and returns/preserves first spelling `1.2+x` |

This directly verifies the issue's raw-provided-version concern after C78: C 8.6 and 9.0 compare provided/requested spellings semantically. Current `origin/rust` implementation does too: native `check_provided` uses `version_matches_exact_for` and the provided/duplicate check uses `compare_versions_for`; VM `provided_status` uses release-aware comparison and exact-match helpers. It does not compare those version spellings as raw bytes.

Recorded source tests already cover most rows: native `package_versions_use_the_pinned_shared_release_policy` covers Tcl 8.6 suffix rejection and Tcl 9 suffix comparisons / exact equivalent loader versions; VM `package_commands_apply_the_pinned_plus_suffix_policy` covers both pins and exact version selection; VM diagnostics tests cover malformed provide, ifneeded, requirements, and vcompare by release; `builtins_e2e.rs::package_version_arguments_match_tcl_validation_and_conflicts` is the broader product-level malformed-version and raw provided-spelling guard. The new matrix adds the direct provided-package exact-equivalence rows for both adapters, including the Tcl 9 `+` alias pair.

No current product binary was run: the fresh runtime binaries were not available for this review. The fixture and oracle outputs are ready for four-way execution once rebuilt; the parity result for current source is from source inspection and existing test definitions, not a fresh run.
