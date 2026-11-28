# BIGIP-NAME-056: Do iRules commands accept unique prefixes of their subcommands, and can a command name itself be abbreviated?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-056
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The registry stores subcommands by full name (`rust/tcl-registry/src/commands/irules/`); if TMM accepts prefixes the analyser must not flag them, and if it does not, `OptionSpec::min_abbrev` must stay unset for them.

## What is needed

Do iRules commands accept unique prefixes of their subcommands, and can a command name itself be abbreviated?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines: BNC\|BIGIP-NAME-056\|tmm0\|abbr\|0\|; BNC\|BIGIP-NAME-056\|tmm0\|cmdabbr\|1\|invalid command name "HTTP::head"; BNC\|BIGIP-NAME-056\|tmm0\|full\|0\|bnc.example; BNC\|BIGIP-NAME-056\|tmm0\|names\|0\|4; BNC\|BIGIP-NAME-056\|tmm0\|nam\|0\|0 | [check-056-tmm](../../tcl/bigip-bq-check-056-tmm.md) |

All evidence files for this question:

- [check-056-tmm](../../tcl/bigip-bq-check-056-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-056:

````markdown
#### BIGIP-NAME-056 — Subcommand abbreviation in iRules commands

- **Question.** Do iRules commands accept unique prefixes of their subcommands, and can a command name itself be abbreviated?
- **Why the toolchain needs it.** The registry stores subcommands by full name (`rust/tcl-registry/src/commands/irules/`); if TMM accepts prefixes the analyser must not flag them, and if it does not, `OptionSpec::min_abbrev` must stay unset for them.
- **Environments.** TMM `HTTP_REQUEST` (lab virtual server; send a request with a `Host` header).
- **Already on record.** Not measured on BIG-IP.

```tcl
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-056
    set bnc_obs {
        full    {HTTP::header value Host}
        abbr    {HTTP::header val Host}
        names   {llength [HTTP::header names]}
        nam     {llength [HTTP::header nam]}
        cmdabbr {set h HTTP::head; $h value Host}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `full` | `0`, the request's Host value | n/a | n/a |
| `abbr` | `0`, to be recorded | n/a | n/a |
| `names` | `0`, header count | n/a | n/a |
| `nam` | `0`, to be recorded | n/a | n/a |
| `cmdabbr` | `1` `invalid command name "HTTP::head"` | S (command names are never abbreviated outside interactive `unknown`) | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
