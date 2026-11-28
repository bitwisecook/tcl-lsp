# Is `HTTP::header NAME VALUE` (no subcommand) accepted, and as what, before and after `HTTP::respond` (BIGIP-NAME-068)?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-068 and section 6 item 9
- **Waiting on it:** `rust/tcl-compiler/src/irules_checks.rs` test `irule1201_http_after_respond_fires`; `rust/tcl-registry/src/commands/irules/` (`HTTP::header` forms)
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

The registry has no such form, so the test stays failing.

## What is needed

The check's harness and two literal rules.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM traffic | Accepted at load. `HTTP::header X-Bnc one` inserts (`exists` then 1; the server received `Cache-Control: no-cache` from the literal rule); `HTTP::header Host` reads. After `HTTP::respond`, `HTTP::header NAME VALUE`, `insert` and `value` all fail at run time with `Can't call after responding - ERR_NOT_SUPPORTED` (uncaught: reset, `iRule execution error`). | [name-068-header-name-value-harness](../../tcl/bigip-bq-name-068-header-name-value-harness.md) · [name-068-literal-pair](../../tcl/bigip-bq-name-068-literal-pair.md) · [name-068-literal-after-respond](../../tcl/bigip-bq-name-068-literal-after-respond.md) |

All evidence files for this question:

- [name-068-header-name-value-harness](../../tcl/bigip-bq-name-068-header-name-value-harness.md)
- [name-068-literal-after-respond](../../tcl/bigip-bq-name-068-literal-after-respond.md)
- [name-068-literal-pair](../../tcl/bigip-bq-name-068-literal-pair.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 9:

```markdown
9. **`HTTP::header NAME VALUE` after a response** is now check
   BIGIP-NAME-068. Until it is run,
   `irules_checks::tests::irule1201_http_after_respond_fires` keeps its
   expectation and stays failing.
```

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-068:

````markdown
#### BIGIP-NAME-068 — `HTTP::header NAME VALUE` with no subcommand, before and after `HTTP::respond`

- **Question.** Does TMM accept `HTTP::header NAME VALUE` (first word a header name, not a subcommand), and as what: a read of `NAME`, an insert, or an error? Is it refused when the rule loads or when the event runs? Does it raise after `HTTP::respond` in the same event?
- **Why the toolchain needs it.** `rust/tcl-compiler/src/irules_checks.rs` test `irule1201_http_after_respond_fires` uses `HTTP::respond 200 content ok; HTTP::header Cache-Control no-cache` and expects IRULE1201. The registry (`rust/tcl-registry/src/commands/irules/`) describes no `HTTP::header` form whose first word is a header name followed by a value, so the command selects no subcommand and the check stays silent. The answer decides whether the registry gains that form or the test's source becomes `HTTP::header insert`. This is not a naming question; it is filed here because it needs a device.
- **Environments.** TMM rule load, then `HTTP_REQUEST` (lab virtual server; send a request with a `Host` header). Load the three rules one at a time and record whether each loads.
- **Already on record.** Not measured on BIG-IP.

```tcl
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-068
    set bnc_obs {
        bare    {HTTP::header Host}
        pair    {HTTP::header X-Bnc one}
        seen    {HTTP::header exists X-Bnc}
        insert  {HTTP::header insert X-Bnc2 two}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
    set bnc_obs {
        after_pair   {HTTP::header X-Bnc3 three}
        after_insert {HTTP::header insert X-Bnc4 four}
        after_read   {HTTP::header value Host}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
```

Then load each of these as its own rule, with the words literal, and record the load result and the `/var/log/ltm` lines for one request:

```tcl
when HTTP_REQUEST { HTTP::header Cache-Control no-cache }
```

```tcl
when HTTP_REQUEST { HTTP::respond 200 content ok; HTTP::header Cache-Control no-cache }
```

There is no Tcl baseline: `HTTP::header` is a TMM command.

| Label | Expected | Basis |
|---|---|---|
| `bare` | to be recorded | n/a |
| `pair` | to be recorded | n/a |
| `seen` | to be recorded (`1` if `pair` inserted) | n/a |
| `insert` | `0`, empty | n/a |
| `after_pair` | to be recorded | n/a |
| `after_insert` | to be recorded | n/a |
| `after_read` | to be recorded | n/a |
| literal rule 1 load | to be recorded | n/a |
| literal rule 2 load and run | to be recorded | n/a |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

The registry needs an `HTTP::header NAME VALUE` insert form and a one-argument read form; the test's expectation (IRULE1201 for it after a respond) is right, as a run-time failure.

## Still open

Other releases.
