# BIGIP-NAME-071: After `HTTP::respond` in `HTTP_REQUEST`, does a later `HTTP::header insert` or a second `HTTP::respond`/`HTTP::redirect` raise or log an error, and do the commands after `drop` or `DNS::return` in the same event still run? Does `HTTP::payload` return data in `HTTP_REQUEST` with no `H

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-071
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The iRules flow checks claim each of these: IRULE1201 (header change after a response), IRULE1202 (a second response), IRULE5002 (commands after `drop` still run, so the drop needs a `return`), IRULE5004 (the same after `DNS::return`), IRULE1005/IRULE1006 (payload needs a collect). The checks are `rust/tcl-compiler/src/irules_checks/`; the examples are in `docs/design/compiler/value-transfers-examples.md`. The test-scrub ledger (`docs/work/test-scrub/ledger/taint.tsv`, cause `irules-checks-dialect-blind-unit`) keeps those tests on this check. None is measured.

## What is needed

After `HTTP::respond` in `HTTP_REQUEST`, does a later `HTTP::header insert` or a second `HTTP::respond`/`HTTP::redirect` raise or log an error, and do the commands after `drop` or `DNS::return` in the same event still run? Does `HTTP::payload` return data in `HTTP_REQUEST` with no `HTTP::collect`?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0], [0, 0], [0, 0]]. Lines: BNC\|BIGIP-NAME-071\|after_drop; BNC\|BIGIP-NAME-071\|after_dns_return | [check-071-tmm-a](../../tcl/bigip-bq-check-071-tmm-a.md) · [check-071-tmm-b](../../tcl/bigip-bq-check-071-tmm-b.md) · [check-071-tmm-c](../../tcl/bigip-bq-check-071-tmm-c.md) |

All evidence files for this question:

- [check-071-tmm-a](../../tcl/bigip-bq-check-071-tmm-a.md)
- [check-071-tmm-b](../../tcl/bigip-bq-check-071-tmm-b.md)
- [check-071-tmm-c](../../tcl/bigip-bq-check-071-tmm-c.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-071:

````markdown
#### BIGIP-NAME-071 — What runs after a response, a drop or a DNS answer, and payload without collect

- **Question.** After `HTTP::respond` in `HTTP_REQUEST`, does a later `HTTP::header insert` or a second `HTTP::respond`/`HTTP::redirect` raise or log an error, and do the commands after `drop` or `DNS::return` in the same event still run? Does `HTTP::payload` return data in `HTTP_REQUEST` with no `HTTP::collect`?
- **Why the toolchain needs it.** The iRules flow checks claim each of these: IRULE1201 (header change after a response), IRULE1202 (a second response), IRULE5002 (commands after `drop` still run, so the drop needs a `return`), IRULE5004 (the same after `DNS::return`), IRULE1005/IRULE1006 (payload needs a collect). The checks are `rust/tcl-compiler/src/irules_checks/`; the examples are in `docs/design/compiler/value-transfers-examples.md`. The test-scrub ledger (`docs/work/test-scrub/ledger/taint.tsv`, cause `irules-checks-dialect-blind-unit`) keeps those tests on this check. None is measured.
- **Environments.** TMM `HTTP_REQUEST` on an HTTP virtual server (a GET and a POST with a 10-byte body); TMM `DNS_REQUEST` on a DNS virtual server for the second rule.

```tcl
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-071
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|payload|[string length [HTTP::payload]]"
    HTTP::respond 200 content "BNC $bnc_id" Connection close
    set bnc_rc [catch {HTTP::header insert X-Bnc71 yes} bnc_r]
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|after_respond_header|$bnc_rc|$bnc_r"
    set bnc_rc [catch {HTTP::respond 200 content again} bnc_r]
    log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|second_respond|$bnc_rc|$bnc_r"
}
```

Load the next two as separate rules (the first on the HTTP virtual server, the second on the DNS virtual server) and record whether the `log` after the terminating command appears:

```tcl
when HTTP_REQUEST { drop; log local0. "BNC|BIGIP-NAME-071|after_drop" }
```

```tcl
when DNS_REQUEST { DNS::return; log local0. "BNC|BIGIP-NAME-071|after_dns_return" }
```

There is no Tcl baseline: these are TMM commands.

| Label | Expected by the checks | Basis |
| --- | --- | --- |
| `payload` | `0` on the POST without a collect | IRULE1006 claim |
| `after_respond_header` | an error or a logged TCL error | IRULE1201 claim |
| `second_respond` | an error or a logged TCL error | IRULE1202 claim |
| `after_drop` | logged (execution continues) | IRULE5002 claim |
| `after_dns_return` | logged (execution continues) | IRULE5004 claim |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
