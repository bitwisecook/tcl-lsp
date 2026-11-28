# BIGIP-NAME-073: Does `::env` exist in TMM, and if so what does it hold?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-073
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`env` is a taint source under the Tcl releases (tclsh 8.4.20 to 9.1.0 print `1` for `info exists env` at file level); the test `it_3 taint::sources::special_variable_sources::env_is_not_a_source_in_irules` claims it is not one under f5-irules. Not measured.

## What is needed

Does `::env` exist in TMM, and if so what does it hold?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines: BNC\|BIGIP-NAME-073\|init\|0\|; BNC\|BIGIP-NAME-073\|req\|0 | [check-073-tmm](../../tcl/bigip-bq-check-073-tmm.md) |

All evidence files for this question:

- [check-073-tmm](../../tcl/bigip-bq-check-073-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-073:

````markdown
#### BIGIP-NAME-073 — Is there an `env` array in TMM

- **Question.** Does `::env` exist in TMM, and if so what does it hold?
- **Why the toolchain needs it.** `env` is a taint source under the Tcl releases (tclsh 8.4.20 to 9.1.0 print `1` for `info exists env` at file level); the test `it_3 taint::sources::special_variable_sources::env_is_not_a_source_in_irules` claims it is not one under f5-irules. Not measured.
- **Environments.** TMM `RULE_INIT` and `HTTP_REQUEST`.

```tcl
when RULE_INIT { log local0. "BNC|BIGIP-NAME-073|init|[info exists ::env]|[expr {[info exists ::env] ? [array size ::env] : {}}]" }
when HTTP_REQUEST { log local0. "BNC|BIGIP-NAME-073|req|[info exists ::env]" }
```

| Label | Tcl 8.4 | Basis |
| --- | --- | --- |
| `init`, `req` | `1` and the process environment | tclsh 8.4.20 |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
