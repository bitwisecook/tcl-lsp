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
