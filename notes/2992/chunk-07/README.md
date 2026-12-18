# #2992 ensemble diagnostics and navigation

## C242 baseline

Fresh CLI and settled LSP binaries built at rust `df34b7b46b0b44f0dd4c3923722d75fd8ec7a32b` reported two W001 diagnostics on the exact audit fixture under each profile from Tcl 8.5 through Tcl 9.1. The valid call after adding the map entry warned at CLI 11:24 and LSP 10:23. The invalid call after restoring the map warned at CLI 13:34 and LSP 12:33. The CLI positions are one-based and the LSP positions are zero-based. The regression at `2ceee5059` pins the restoration diagnostic and requires silence on successful dispatch.

The [native replay](native/receipt.md) used the five current and three archived pins. All seven ensemble-capable releases exited 0 with empty stderr. The added subcommand ran, the built-in size control returned 1 and the restored map rejected the added name. Tcl 8.4.20 rejected the unavailable namespace ensemble command.

To repeat the product replay, run from the product checkout. Set `receipt` to this directory in the audit checkout.

```bash
source scripts/dev/agent-build-env.sh
make ensure-bigip-control-rs
cargo build --locked -p tcl-cli -p tcl-lsp-server --bin tcl --bin tcl-lsp-server
python3 "$receipt/run-c242.py" "$receipt/native/builtin-dict-ensemble.tcl" "$receipt/replay" red
```

[Fresh CLI output](baseline-c242/cli.json) · [Tcl 8.5 LSP](baseline-c242/lsp-tcl8.5.json) · [Tcl 8.6 LSP](baseline-c242/lsp-tcl8.6.json) · [Tcl 9.0 LSP](baseline-c242/lsp-tcl9.0.json) · [Tcl 9.1 LSP](baseline-c242/lsp-tcl9.1.json)

## C242 candidate

The exact LSP regression failed before any analyser change. Its first Tcl 8.5 assertion reported both the valid call at 0-based 10:23 and the restored control at 12:33. The revised analyser uses the registry's resolved dictionary operand shape to record the literal keys contributed by a load-time replacement. An ensuing definite map write expires those keys. Computed dictionary contents remain unknown.

Fresh CLI and settled LSP on `4b891f7ad2105a13fcdc10249b34a7bb717657fc` saw only the restored call across Tcl 8.5, 8.6, 9.0 and 9.1. Use the same command sequence above with `green`. Both focused C242 LSP tests passed, including unique-prefix `::dict repla`, two pairs, a map query and an unreachable setter. All seven ensemble-capable pins returned `{A sample} {B sample}` and `1 1` for the [additional control](map-query.tcl), with [empty stderr and exit 0](map-query-native.tsv). Both existing Tk merge controls passed. Both local gates passed at `0111372c9`, including all 30 smoke tests. The #3057 Tk merge at `566b5b4cf` changed the shared generated registry ledger. The candidate merged it as `9be775c2d`. Regenerating the combined registry ledger left a clean diff. The clean merge replay is pending. [Local gate receipt](candidate-c242/validation-gates.txt)

[Fresh CLI output](candidate-c242/cli.json) · [Tcl 8.5 LSP](candidate-c242/lsp-tcl8.5.json) · [Tcl 8.6 LSP](candidate-c242/lsp-tcl8.6.json) · [Tcl 9.0 LSP](candidate-c242/lsp-tcl9.0.json) · [Tcl 9.1 LSP](candidate-c242/lsp-tcl9.1.json)

## C6 rename verification

The existing #2811 fix refused `work` to `job` under `wo*` on all four profiles in the fresh `4b891f7ad` LSP. It returned two edits for `worker` under the glob and three for `job` under a literal export, including the export word. Applying every returned edit preserved stdout `1\n`, empty stderr and zero exit status on all seven Tcl pins. The candidate contains the merged #2811 at `1e67164c8`.

```bash
python3 "$receipt/c6/run-c6.py" "$receipt/c6" "$receipt/c6/replay"
```

[Refusal under wo*](c6/replay-c6/glob-job-tcl9.0.json) · [Glob edits](c6/replay-c6/glob-worker-tcl9.0.json) · [Literal edits](c6/replay-c6/literal-job-tcl9.0.json) · [Archived pins](c6/replay-c6/archive-pins.tsv)


## Independent follow-up review

The fresh `9be775c2d` candidate warned on a valid call after bare-name
configuration of `dict` from inside a namespace and missed the warning
after the same namespace restored the map. All four current
ensemble-capable Tcl pins ran the valid call and rejected the restored
key. The [fail-first LSP test](review/e2e-red.txt) reported W001 on
zero-based line 3 where it should report it on line 6.

The fresh CLI also omitted W145 for `dict i` when an uncalled procedure
contained a literal map entry for `i`. The settled LSP retained W145 in
the same control. Native Tcl rejected the ambiguous `i`. The revised
candidate `760a76c90` consults the positioned receiver for the
diagnostic-only key set, expires the set on a reachable map assignment and
keeps the existing navigation exemption after the registry's abbreviation
and availability checks. The four focused integration tests passed at
`760a76c90`. [LSP namespace control](review/lsp-dict_map_configure_uses_the_visible_builtin.json) · [LSP ambiguity control](review/lsp-deferred_dict_map_does_not_hide_ambiguous_subcommand.json) · [Seven native namespace controls](review/namespace-native.tsv)

Clippy's handler-length check prompted the equivalent receiver setup
refactor at `3d454d801`. Both local gates passed with all 30 smoke tests and a clean tracked tree. Fresh CLI and settled LSP passed all four exact pairs and four control pairs on that head. [Local gates](final-candidate/local-gates.txt) · [Exact positions](final-candidate/final-candidate-exact.txt) · [Product controls](final-candidate/final-candidate-controls.txt)

[PR #3061](https://github.com/bitwisecook/tcl-lsp/pull/3061) opened at `fab730f71` with the disjoint `5fef6418a` background-error merge under Q05.5. Exact-head CI and review are pending.

## PR review control

[PR #3061 review](https://github.com/bitwisecook/tcl-lsp/pull/3061#discussion_r4950744583)
showed that `-subcommands {size}` can exclude keys from a configured map.
The fail-first LSP test at `75b47d856` reported only the final restored
W001 at zero-based line 12. It omitted both calls while the explicit list
was in force, at lines 6 and 8. The second replacement uses
`::tcl::dict::replace` because `dict replace` itself is unavailable while
the ensemble only dispatches `size`. All seven Tcl pins ran the exact
restriction orderings, the empty-list reset and the final map restoration.

[Fail-first test](review/explicit-subcommands-red.txt) · [Native fixture](review/explicit-subcommands-native.tcl) · [Seven native controls](review/explicit-subcommands-native.tsv)

Candidate `7f195597d` tracks whether the assigned subcommand list can
restrict the map. A query leaves the restriction in effect, and a definite
empty list restores map-based lookup. Review branch `d5f131090` includes the
disjoint optimiser merge from `e48bf4fc3` and passed both local gates with all 30 smoke tests. [PR #3061](https://github.com/bitwisecook/tcl-lsp/pull/3061) now uses that exact head. The [first review thread](https://github.com/bitwisecook/tcl-lsp/pull/3061#discussion_r4950744583) is resolved.

All five focused integration tests passed on `d5f131090`. Fresh settled
LSP probes reported W001 exactly on zero-based lines 6, 8 and 12 on all
four Tcl profiles. [Green product receipts](review/explicit-subcommands-green/)

A fresh rebuild of the revised PR head passed all four fresh
exact CLI/settled LSP pairs and the five product control pairs, including
the explicit subcommand restriction. [Exact positions](review/updated-pr/updated-pr-exact.txt)
· [Control results](review/updated-pr/updated-pr-controls.txt)
· [Local gates](review/updated-pr/local-gates.txt)

## Expanded configure review control

[Re-review of PR #3061](https://github.com/bitwisecook/tcl-lsp/pull/3061#discussion_r4951151618)
found that a successful setter followed by an empty argument expansion
could leave expired keys in the diagnostic evidence. The fail-first
regression `aeca9f94a` exercises both `-map $saved {*}{}` and a computed
expansion that supplies the entire `-map` option. Both calls run and
restore dispatch on all seven native pins. The earlier product head
omitted W001 at both restored calls. Candidate `0cab27d40` expires evidence
when a reachable configuration for a known receiver uses expanded
options, and only accepts new keys from an unexpanded assignment.

[Fail-first test](review/expanded-map/e2e-red.txt) · [Fresh red LSP](review/expanded-map/lsp-red.json) · [Native fixture and results](review/expanded-map/)

All six focused integration tests passed at `0cab27d40`. Fresh settled
LSP probes gave W001 on zero-based lines 5 and 10 only on each Tcl
8.5–9.1 profile. [Green product receipts](review/expanded-map/green/)

The independent follow-up showed that an empty option expansion can be a
query, that option prefixes are legal on the configure operation and
that leading parameters change the subcommand position. Red tests at
`2669c4e95` reproduced both diagnostic differences. The consolidated
revision `f559526d8` uses the shared configure-option resolver and expires
only the map evidence a write can change. Opaque additions stay
conservative. Eight focused tests pass on that revision.

The abbreviation and empty-query fixture passed on all seven native
pins. The parameter control passed on all six supporting releases, with
the expected unavailable-option error on Tcl 8.5.19.
[Fail-first and fixed tests](review/configure-model/) · [Native abbreviation cases](review/configure-model/abbreviated-native.tsv) · [Native parameter cases](review/configure-model/parameters-native.tsv)

Fresh settled LSP on `f559526d8` also passed the abbreviation and
empty-query control on Tcl 8.5–9.1 and the parameter control on Tcl
8.6–9.1. [Release-profile results](review/configure-model/green/)

Both local gates passed with all 30 smoke tests on `f559526d8`. Fresh
CLI and settled LSP passed all four exact profile pairs and all eight
additional product controls. [Local gates](review/consolidated-pr/local-gates.txt)
· [Exact profile results](review/consolidated-pr/final-review-exact.txt)
· [Control results](review/consolidated-pr/final-review-controls.txt)

[PR #3061](https://github.com/bitwisecook/tcl-lsp/pull/3061) now carries
`7e136e07a` with the disjoint #3063 sync. Both earlier review threads
are resolved, and exact-head CI and re-review are in progress.

## Redirected dictionary operation review control

[Review of PR #3061](https://github.com/bitwisecook/tcl-lsp/pull/3061#discussion_r4951597253)
found that a literal map can redirect `dict replace` even when the
`dict` head is the original builtin. The regression at `ade0984f8`
failed before the fix. Its direct and abbreviated replacement calls
omitted W001 after the replacement procedure installed a map with only
`size`. The positive control calls the qualified dictionary implementation
to install a real new key.

Revision `32eff28c9` checks possible redirects before trusting registry
dictionary semantics. The setter's value is evaluated against the earlier
configuration, including when a call contains two map options. All nine
focused tests pass. All seven native Tcl pins agree on the denied calls
and on dispatch through the real replacement result.
[Fail-first and green tests](review/redirected-replace/) · [Native results](review/redirected-replace/native.tsv)

Fresh settled LSP on `32eff28c9` reports W001 at zero-based lines 5,
9, 12 and 15 on Tcl 8.5, 8.6, 9.0 and 9.1. The qualified
implementation control remains callable. [Release-profile results](review/redirected-replace/green/)

The public PR advanced to `32eff28c91bfb0fe665fff557784dab59acbde4a` after both
local gates passed, including all 30 smoke tests. On that checkout, freshly
built products agreed on all four exact pairs and nine additional control
pairs. The redirected-replace fixture reported W001 on one-based lines 6, 10,
13 and 16 in both products. The third review thread was answered and resolved.
[Local gates](review/redirected-replace/local-gates.txt) · [Exact replay](review/redirected-replace/final-exact/) · [Controls](review/redirected-replace/final-controls/) · [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49885017365)

## Opaque dispatch review control

The [fourth review](https://github.com/bitwisecook/tcl-lsp/pull/3061#discussion_r4951946864)
found that a variable-valued map can redirect `dict replace`. The
[fail-first test](review/opaque-dispatch/fail-first.txt) at `4fb809a72`
also covers a dictionary replacement with an opaque base and a map that
omits `replace` so the ensemble's unknown handler selects it. The earlier
candidate suppressed all three W001 diagnostics. The final native fixture
clears the unknown handler before checking the last removed key. It runs
on all seven ensemble-capable pins and returns `1`, `sample`, `1`, and
`1`, each on its own line, with empty stderr and zero status.
[Fixture](review/opaque-dispatch/opaque-dispatch-native.tcl) · [Native replay](review/opaque-dispatch/native.tsv)

The candidate `5cb2ab229` invalidates the default dispatch after a reachable
map write. A registry-resolved direct backing command can still supply the
added keys. The exact C242 addition runs before the first map write and
keeps its original fixture.

Independent read-only review found two separate ways to reach a different
command with the original map. `-prefixes 0` can send an abbreviated call
through the unknown handler. Rebinding `::tcl::dict::replace` changes the
operation reached through the default map. Both LSP regressions failed at
`cacb0b0be`, and all seven native pins agree on the two controls. The
follow-up `3d78d9ae8` checks the positioned backing binding and the
configure option before trusting the ensemble invocation.
[Fail-first tests](review/backing-prefix/fail-first.txt) · [Disabled-prefix Tcl replay](review/backing-prefix/prefix-native.tsv) · [Rebound-backing Tcl replay](review/backing-prefix/backing-native.tsv)

Clippy flagged the number of booleans in the dispatch state. The public
revision `3cccd14af2b8402e9a30c9f190e3425a2ce59d2d` represents a map write
and its proven keys together. Both local gates passed, including all 30
Rust smokes. All twelve focused cases, three Tk integration controls and
sixteen fresh CLI/settled LSP pairs passed on that revision.
[Local gates](review/backing-prefix/local-gates.txt) · [Exact replay](review/backing-prefix/key-state-final-exact.txt) · [Control replay](review/backing-prefix/key-state-final-controls.txt) · [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49891580992)

## Substitution setter review control

`fd17bb58b0d1f0873699bb579d64722c21ffdd25` merges `rust` at `c9321c731`
(#3050), outside the C242 paths. Its newly built CLI and LSP passed all
sixteen existing pairs. [Exact replay](review/nested-setters/synced-3050-exact.txt) · [Control replay](review/nested-setters/synced-3050-controls.txt)

The [fifth review](https://github.com/bitwisecook/tcl-lsp/pull/3061#discussion_r4952390167)
found that an assignment in a command substitution can restore the old map
while the analyser retains the added key. The [fail-first control](review/nested-setters/fail-first.txt)
at `5df80c32a` omitted both expected warnings. It also covers a query,
a short-circuited setter and a new overlay installed inside a substitution.
The [native Tcl pins](review/nested-setters/native.tsv) all run the same
fixture and reject the added key after each real restoration. `4b81ffa1a`
routes the existing configure tracker through the reachable nested hook.

The first nested-hook revision also expired the evidence in the
short-circuited expression because the diagnostic walker still visits that
operand. `cf2d2912a` uses the expression operand reachability visitor to
mark proven skips for the execution hook while preserving diagnostics.
All thirteen C242 tests and the two W140 substitution controls passed.
Fresh settled LSP showed W001 only on the two restored calls, on one-based
lines 8 and 12. [Intermediate test](review/nested-setters/expression-before.txt) · [Focused tests](review/nested-setters/focused-green.txt) · [Fresh LSP replay](review/nested-setters/settled.json)

The gated revision `a096e6d20252d4606184720ea5b85f632dcefc67` shares one
typed configure operation selection and regenerates the registry ledger.
Both local gates passed, including all 30 Rust smoke tests. All thirteen
C242 tests, five Tk and W140 controls and seventeen fresh CLI/settled LSP
pairs passed. The public head `ad7f5eee6214d8ae1a970a5958de839d6930f569`
merges disjoint `d2c967d87` (#3058) under Q05.5.
[Local gates](review/nested-setters/local-gates.txt) · [Exact replay](review/nested-setters/typed-final-exact.txt) · [Control replay](review/nested-setters/typed-final-controls.txt) · [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49900402283)

Freshly built CLI and settled LSP repeated all seventeen pairs on the
synced public head `ad7f5eee6214d8ae1a970a5958de839d6930f569`. Exact-head
review completed with all five historical threads resolved and zero open
threads. [Exact replay](review/nested-setters/synced-3058-exact.txt) · [Control replay](review/nested-setters/synced-3058-controls.txt) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3061#issuecomment-7780647681)

## Operator handoff

The release fix is pushed to both work branches and review completed on the public head. Exact-head CI was still running when the operator requested handoff. The merge and clean replay are pending. [Resume instructions, fixtures and scripts](handoff/README.md)

## Resumed candidate

`8707c4e46fefc92734c18ea0819676167bbb2be6` syncs `rust` at `4409034e`. Both
local gates passed on that exact head, with 30 Rust smoke tests, all 13 C242
integration cases and both W140 substitution controls. Fresh CLI and settled
LSP agreed on all 17 fixture and profile pairs. Exact-head review completed
without findings. [Local gates](review/resume-4409034e/local-gates.txt) ·
[Exact replay](review/resume-4409034e/exact.txt) · [Control replay](review/resume-4409034e/controls.txt) ·
[CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50268205575) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3061#issuecomment-7780647681)

Required CI exposed a standalone runtime mismatch from the shared C176
parity vector added by #3150. The bignum-enabled `tclsh_parity` integration
suite fails identically on current `rust` `4409034e` and the C242 candidate
`8707c4e46`. In Tcl 8.4 file mode the runtime stops at `${a(z)}` on line 13;
the native reference prints `1 1 1` for the whole line. The successful
`rust` push's runtime job skipped the parity suite because that path gate
was false. [Candidate CI failure](https://github.com/bitwisecook/tcl-lsp/actions/runs/50268205575/job/155043668941) · [Matched local baseline and candidate failure](review/resume-4409034e/runtime-parity-baseline.txt)

LSP partition 2 also reported a final persistence assertion in the existing
`watched_index_facts_wait_for_an_active_request_to_finish` test. That test
passed three consecutive isolated repetitions on the exact candidate.
[CI failure](https://github.com/bitwisecook/tcl-lsp/actions/runs/50268205575/job/155045709024) ·
[Local repetitions](review/resume-4409034e/index-persistence-replay.txt)
