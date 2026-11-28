# BIGIP-NAME-070: Does TMM pass the backslashes of a braced argument through unchanged, as Tcl 8.4 does (in a brace group only backslash-newline is replaced)?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-070
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`vendor_source_literal_units` (`rust/tcl-syntax/src/naming/vendor_source.rs`) reads a braced word that holds a backslash and no backslash-newline as its content bytes, so a handler's `regsub -all {[][{}()*+?.\\^$|]} $s {\\&}` is recognised as the regex-escaping form (the `REGEX_LITERAL` colour behind T103 suppression and T106) and a braced pattern ends the T102 option scan. Read it together with item 11 of §6 (issue #2151, the F5 string character model): both concern the bytes TMM keeps for a word.

## What is needed

Does TMM pass the backslashes of a braced argument through unchanged, as Tcl 8.4 does (in a brace group only backslash-newline is replaced)?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines:  | [check-070-tmm](../../tcl/bigip-bq-check-070-tmm.md) |

All evidence files for this question:

- [check-070-tmm](../../tcl/bigip-bq-check-070-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-070:

````markdown
#### BIGIP-NAME-070 — A backslash inside a braced argument

- **Question.** Does TMM pass the backslashes of a braced argument through unchanged, as Tcl 8.4 does (in a brace group only backslash-newline is replaced)?
- **Why the toolchain needs it.** `vendor_source_literal_units` (`rust/tcl-syntax/src/naming/vendor_source.rs`) reads a braced word that holds a backslash and no backslash-newline as its content bytes, so a handler's `regsub -all {[][{}()*+?.\\^$|]} $s {\\&}` is recognised as the regex-escaping form (the `REGEX_LITERAL` colour behind T103 suppression and T106) and a braced pattern ends the T102 option scan. Read it together with item 11 of §6 (issue #2151, the F5 string character model): both concern the bytes TMM keeps for a word.
- **Environments.** TMM `HTTP_REQUEST` (lab virtual server, any request).
- **Already on record.** Not measured on BIG-IP.

```tcl
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-070
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|len|[string length {a\\b}]"
    binary scan {a\\b} H* bnc_h
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|hex|$bnc_h"
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|quote|[regsub -all {[][{}()*+?.\\^$|]} a.b {\\&}]"
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|cont|[string length {a\
b}]"
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
}
```

| Label | Tcl 8.4 | Basis | Tcl 8.5 to 9.1 |
|---|---|---|---|
| `len` | `4` | tclsh 8.4.20 | same |
| `hex` | `615c5c62` | tclsh 8.4.20 | same |
| `quote` | `a\.b` | tclsh 8.4.20 | same |
| `cont` | `3` (backslash-newline becomes a space) | tclsh 8.4.20 | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
