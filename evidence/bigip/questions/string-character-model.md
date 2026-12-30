# How many characters does `string length` count for non-ASCII text in TMM and scriptd, and which literals can a rule contain?

- **Status:** partly answered
- **Asked by:** `docs/work/name-handling/plan.md` Q28; `docs/work/name-handling/bigip-name-checks.md` section 6 item 11 (issue #2151); item 23 (TS-05)
- **Waiting on it:** `character_model` in `rust/tcl-dialect/src/model/family.rs` (`Family::F5Tcl`, `Family::F5Irules` answer `Utf16CodeUnits` with no measurement); `canonical_builds_resolve_measured_capabilities`; `measured_counted_lengths_keep_dynamic_bytes_and_literal_strings_separate_from_host`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`4 240` means `BmpCharsElseUtf8Bytes` (stock 8.4.20), `2 55357` `Utf16CodeUnits`, `1 128512` neither.

## What is needed

The probe of item 11 in TMM and a `cli script`; since TMM has no `encoding`, the character also arrives as a request header.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli, iApp, iCall, tclsh 8.4/8.5 | `encoding convertfrom utf-8 \xF0\x9F\x98\x80` → `4 240`; `中` → 1 character, `scan` 20013, bytelength 3. | [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md) · [format-clock-expr-iapp](../../tcl/bigip-bq-format-clock-expr-iapp.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | TMM has no `encoding` command. A header value `😀` counts 4 characters, first `scan` 240; `é` 1 (233), `中` 1 (20013). | [string-length-header-astral](../../tcl/bigip-bq-string-length-header-astral.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | rule loader | Any 2- or 3-byte UTF-8 in rule source (literal, braced or comment) is refused with `braces are required around the expression`; 4-byte characters load and count 4 (`string length "😀"` is 4). Through REST the pattern differs. | [irule-source-utf8-21.1](../irule-source-utf8-21.1.md) · [source-literal-utf8-astral-4-byte](../../tcl/bigip-bq-source-literal-utf8-astral-4-byte.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iControl REST | Raw UTF-8 sent through REST behaves exactly like tmsh (2- and 3-byte refused, 4-byte accepted and stored intact). JSON `\uXXXX` escapes do not deliver the character: `中` was stored as the bytes `0c 07`, `é` as a lone `e9`, `☃` truncated the text; the earlier REST acceptance of `中` was of two control bytes. | [irule-source-utf8-21.1](../irule-source-utf8-21.1.md) |

All evidence files for this question:

- [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md)
- [format-clock-expr-iapp](../../tcl/bigip-bq-format-clock-expr-iapp.md)
- [source-literal-utf8-astral-4-byte](../../tcl/bigip-bq-source-literal-utf8-astral-4-byte.md)
- [source-literal-utf8-bmp-3-byte](../../tcl/bigip-bq-source-literal-utf8-bmp-3-byte.md)
- [source-literal-utf8-braced-astral-4-byte](../../tcl/bigip-bq-source-literal-utf8-braced-astral-4-byte.md)
- [source-literal-utf8-braced-bmp-3-byte](../../tcl/bigip-bq-source-literal-utf8-braced-bmp-3-byte.md)
- [source-literal-utf8-braced-latin-2-byte](../../tcl/bigip-bq-source-literal-utf8-braced-latin-2-byte.md)
- [source-literal-utf8-latin-2-byte](../../tcl/bigip-bq-source-literal-utf8-latin-2-byte.md)
- [source-literal-utf8-rest-astral-4-byte](../../tcl/bigip-bq-source-literal-utf8-rest-astral-4-byte.md)
- [source-literal-utf8-rest-bmp-3-byte](../../tcl/bigip-bq-source-literal-utf8-rest-bmp-3-byte.md)
- [source-literal-utf8-rest-latin-2-byte](../../tcl/bigip-bq-source-literal-utf8-rest-latin-2-byte.md)
- [string-length-astral-eval](../../tcl/bigip-bq-string-length-astral-eval.md)
- [string-length-bmp-and-astral](../../tcl/bigip-bq-string-length-bmp-and-astral.md)
- [string-length-header-astral](../../tcl/bigip-bq-string-length-header-astral.md)
- [string-length-literal-refused](../../tcl/bigip-bq-string-length-literal-refused.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q28:

```markdown
- **Q28. Character counts and the `scriptd` character model.** How many characters does `string length` count for a BMP literal under `tmm`, and what is the character model under `scriptd` (an iApp implementation and tmsh)? **Open**, for a lab probe ([370](../../design/registry/model/370-dialect-grammars.md)).
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 11:

```markdown
11. **String character model** (issue #2151). Not a naming question; filed
    here so it is measured on the same visit. `Family::F5Tcl` and
    `Family::F5Irules` answer `StringCharacterModel::Utf16CodeUnits`
    (`character_model`, `rust/tcl-dialect/src/model/family.rs`), an
    inference with no measurement behind it. Run in both TMM and a tmsh cli
    script:
    `set s [encoding convertfrom utf-8 "\xF0\x9F\x98\x80"]; puts "[string length $s] [scan [string index $s 0] %c]"`
    (in TMM, `log local0.` the same string from `RULE_INIT`). Do not put a
    hex digit after the last `\x80`: in 8.4 `\x` consumes every following hex
    digit. `4 240` means `BmpCharsElseUtf8Bytes`, as stock 8.4.20 prints;
    `2 55357` means `Utf16CodeUnits`, the current value; `1 128512` means
    neither. Record the result and the build; the arm then cites it like its
    neighbours in `canonical_builds_resolve_measured_capabilities`.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 23:

```markdown
23. **TS-05, string lengths and maths.** Tests: `measured_counted_lengths_keep_dynamic_bytes_and_literal_strings_separate_from_host`, `authored_functions_keep_independent_worker_random_and_precision_contexts`. Log `[string length "😀"]`, `[string length $x]` for the byte strings the test builds, `[expr {abs(077)}]`, `[expr {sqrt(2)}]` per TMM. Confirms: the counts and the doubles the tests assert (the static `4 4 8 3` row for the lengths), the same on every TMM.
```


## What the answers mean

F5 is `BmpCharsElseUtf8Bytes` in every context, like stock 8.4: `Utf16CodeUnits` is wrong for `Family::F5Tcl` and `Family::F5Irules`. Separately, a rule cannot contain BMP non-ASCII text at all on 21.1.

## What the simulator does

The iRule simulator runs on the Tcl 9.1 engine, so a list an iRule builds is written and read by 9.1's rules. `string length` alone follows the counts above. Two answers differ from Tcl 8.4: `list #a b` gives `{#a} b` where 8.4 gives `#a b`, and `lindex {a\x4142 b} 0` gives `aA42` where 8.4 gives `aB`. `both_realms_hold_the_engine_s_lists` pins them.

## Still open

Both list answers, in TMM: `log local0. "[list #a b] [lindex {a\x4142 b} 0]"`. Stock 8.4 answers `#a b aB`.
