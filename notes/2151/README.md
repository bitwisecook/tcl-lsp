# #2151 — the F5 families' `character_model`

Owner: group 15 agent (session claude/determined-dijkstra-altm52).

## Appliance evidence (already answered; not re-asked)

`evidence/bigip/questions/string-character-model.md` on branch `bigip-21-question-answers`, status
**answered on 21.1** (BIG-IP 21.1.0.1 build 0.0.26, 2026-11-28):

| context | observation | evidence file (`evidence/tcl/`) |
|---|---|---|
| tmsh cli script, iApp, iCall | `encoding convertfrom utf-8 "\xF0\x9F\x98\x80"` → `string length` 4, first `scan %c` 240; `中` → 1 20013 (bytelength 3) | `bigip-bq-format-clock-expr-cli.md`, `-iapp.md`, `-icall.md` (`char-model`, `char-bmp` rows) |
| TMM traffic | header value `😀` → length 4, bytelength 4, first char 240; `é` 1 (233); `中` 1 (20013) | `bigip-bq-string-length-header-astral.md` |
| TMM rule source | `set s "😀"` loads; `string length` 4, bytelength 4 on every TMM | `bigip-bq-source-literal-utf8-astral-4-byte.md` |
| TMM | `encoding` is not a command | `bigip-bq-identity-tmm.md` |

The question file's own reading: F5 is `BmpCharsElseUtf8Bytes` in every context, like stock 8.4; `Utf16CodeUnits` is
wrong for `Family::F5Tcl` and `Family::F5Irules`. A rule cannot contain 2- or 3-byte UTF-8 at all on 21.1 (a separate
loader fact; not part of this issue).

## Product symptom (baseline rust 79857da2 + unrelated #2413 trait; binary mtime 2026-12-08T21:24:21Z)

```
python3 .claude/skills/tcl-probe/tcl_probe.py diag w232.irul w232-control.irul --show-suppressed --dialect f5-irules
```

[w232.irul](w232.irul): `set s "😀"; set i 3; log local0. "c [string index $s $i]"` in RULE_INIT →
`W232 4:37 string index: '3' resolves to 3 (string has 2 characters); returns empty string.` On 21.1 the literal has
4 characters, so index 3 is in range and W232 is false. [w232-control.irul](w232-control.irul) uses index 4, which is
out of range on the appliance too; its W232 is right but says "2 characters".

`tcl opt` does not fold `string length "😀"` either way (a non-ASCII subject declines).

## Owners

`CoreProfileId::character_model` (`rust/tcl-dialect/src/model/family.rs`, the `F5Tcl | F5Irules` arm, still carrying
the "deliberately left as it was" comment) and a hard-coded copy in `DialectProfile::character_model`
(`rust/tcl-dialect/src/profile.rs`), which W232's `BoundsRelease` reads. Plan: the family arm takes the measured
variant with a measurements §4 citation; the profile reads the family model for F5 profiles instead of a copy.

## Fix (branch claude/group15-2151, fast-forwarded to rust 0f9271d8)

- `CoreProfileId::character_model` (`rust/tcl-dialect/src/model/family.rs`): `Family::F5Tcl | Family::F5Irules` →
  `BmpCharsElseUtf8Bytes`, citing measurements §4 *String character counts*; `canonical_builds_resolve_measured_capabilities`
  asserts it. The method becomes `pub(crate)`.
- `DialectProfile::character_model` (`rust/tcl-dialect/src/profile.rs`) no longer carries its own F5 copy: an F5 profile
  reads its core's model through `f5_core_release`, the release lookup `f5_core_expr_grammar` already used.
  `f5_profiles_do_not_inherit_the_tcl_8_4_character_model` becomes `f5_profiles_read_their_core_character_model`
  (agreement with the core, and the measured value, for f5-irules, f5-tmsh, f5-iapps).
- `docs/design/f5/bigip-irule-parser-measurements.md` §4 gains *String character counts*, linking the evidence pinned at
  bigip-21-question-answers 9549e6a2.
- LSP regression `f5_string_index_counts_characters_as_big_ip_does_2151` (`rust/tcl-lsp-server/tests/e2e/diagnostics.rs`):
  iRule `string index "😀" 3` has no W232; index 4 has exactly one, "past the end (4)"; the tmsh proc form has none.

Red (fix stashed, base 79857da2):

```
cargo test -p tcl-lsp-server --test e2e f5_string_index_counts_characters_as_big_ip_does_2151
test diagnostics::f5_string_index_counts_characters_as_big_ip_does_2151 ... FAILED
panicked at rust/tcl-lsp-server/tests/e2e/diagnostics.rs:4614:5   (the index-3 assertion)
  W232 "string index: index $i is 3, past the end (2) — silently returns the empty string."
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1776 filtered out
```

Green (fix applied, base 0f9271d8): `test result: ok. 1 passed; 0 failed; ... 1776 filtered out`.

## PR https://github.com/bitwisecook/tcl-lsp/pull/2826 (commit 3509fbf96c on rust f427bca5)

Suites, one command at a time (`scripts/dev/agent-build-env.sh`): `cargo test -p tcl-dialect` 207 passed / 0 failed —
after its first run failed `canonical_builds_resolve_measured_capabilities` at `family.rs:1200` because the scriptd
(iApp, 32-bit) assertion still expected `Utf16CodeUnits`; the iApp evidence covers that build, so the assertion now
expects the measured model. `cargo test -p tcl-compiler` 10522 / 0; `cargo test -p tcl-lsp-server` 2475 / 0.
`make rust-check` exit 0 after `cargo fmt --all` (its first run failed only on rustfmt). `make prep-pr` exit 0.

Fresh probe after the fix: `w232.irul` (index 3) has no W232; `w232-control.irul` (index 4) has `W232 4:37 string
index: '4' resolves to 4 (string has 4 characters)`.

## CI follow-up (commit 57a569f587)

CI `rust-tests-shard (5/5)` on 3509fbf96c failed two `tcl-registry` tests (shards 1–4 green): with the F5 model now
8.4's, `TargetSemantics::of` keeps the base's character-model answer, so `😀` counts 4 under `f5-irules`/`f5-iapps`
instead of declining. Red locally: `cargo test -p tcl-registry --lib value_transfer::const_ops::tests` → FAILED
`a_declared_base_release_is_the_release` (left `Some(BmpCharsElseUtf8Bytes)`, right `None`) and
`character_counts_need_a_release_only_off_the_basic_plane` (left `Ok(..)`, right `Err(ReleaseAmbiguous(CharacterModel))`).
Tests updated to the measured counts; `value-evaluation.md` and the KCS fold-by-dialect page drop "no TMOS measurement
settles yet". Green: 17 passed; `cargo test -p tcl-registry --no-fail-fast` 1470 passed / 0 failed; `make rust-check`
exit 0; `make prep-pr` exit 0. Lesson: the crate suites run were the touched crates; `tcl-registry` reads the model too.

## Base merge 3ff44073af (rust c15ee09e0a, includes #2821 serde fix)

`git merge origin/rust` (no conflicts), `cargo fmt --all --check` clean, `cargo check -p tcl-dialect -p tcl-registry -p tcl-lsp-server --all-targets` exit 0; pushed so the required cargo-deny re-runs.

User instruction (2026-12-09 ~10:04Z): when all group 15 PRs are ready, pause; do not merge and do not enable auto-merge. auto_merge is null on #2816, #2826, #2840, #2848.

CI blocked 2026-12-09T12:56Z: #2826 run 48225284171 had every queued job cancelled with no runner at 10:18Z (and 10:43Z on #2848) — not a test failure; the jobs that ran passed. One re-run of failed jobs (attempt 2, 12:04/12:14Z) was cancelled the same way at 12:48Z. One re-run used; awaiting user (re-run, or say to re-run again). No merge, auto_merge null.

User instruction (2026-12-09 ~13:16Z): do not run any CI (no re-runs, no CI-triggering pushes); the coordinator handles CI. Still no merging and no auto-merge.
Clarified (~13:45Z): pushing is allowed, but cancel the CI run a push starts; never start CI.
