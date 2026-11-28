# BIGIP-NAME-049: Is a `static::` variable set in `RULE_INIT` readable in a traffic event and inside a proc on every TMM, under each spelling?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-049
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

CMP behaviour of `static::` is modelled by `AuthoredTmmStaticPolicy::RuleInitPublication`; the spellings accepted by `$` substitution decide what the analyser links to the `RULE_INIT` definition.

## What is needed

Is a `static::` variable set in `RULE_INIT` readable in a traffic event and inside a proc on every TMM, under each spelling?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines: BNC\|BIGIP-NAME-049\|tmm0\|abs\|0\|INIT; BNC\|BIGIP-NAME-049\|tmm0\|dollar\|0\|INIT,INIT,INIT; BNC\|BIGIP-NAME-049\|tmm0\|event\|0\|INIT; BNC\|BIGIP-NAME-049\|tmm0\|inproc\|0\|INIT | [check-049-tmm](../../tcl/bigip-bq-check-049-tmm.md) |

All evidence files for this question:

- [check-049-tmm](../../tcl/bigip-bq-check-049-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-049:

````markdown
#### BIGIP-NAME-049 — `static::` across events, procs and TMMs

- **Question.** Is a `static::` variable set in `RULE_INIT` readable in a traffic event and inside a proc on every TMM, under each spelling?
- **Why the toolchain needs it.** CMP behaviour of `static::` is modelled by `AuthoredTmmStaticPolicy::RuleInitPublication`; the spellings accepted by `$` substitution decide what the analyser links to the `RULE_INIT` definition.
- **Environments.** TMM `RULE_INIT` + `HTTP_REQUEST` (lab virtual server; send enough requests to reach every TMM).
- **Already on record.** Build 0.0.26: a `RULE_INIT` seed is visible on all four TMMs; a write, unset or recreate in an event stays on the TMM that executed it (`docs/design/analysis/name-resolution-proofs/bigip-static-state-tmm-locality.md`, `bigip-variable-static-event-currency.md`). The `::static::` and `${static::x}` spellings are not measured.

```tcl
when RULE_INIT { set static::bnq49 INIT }
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-049
    set bnc_obs {
        event  {set static::bnq49}
        abs    {set ::static::bnq49}
        inproc {proc ::bnq49p {} {return $static::bnq49}; set r [::bnq49p]; rename ::bnq49p {}; set r}
        dollar {set r "$static::bnq49,${static::bnq49},$::static::bnq49"}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
}
```

**Expected.** No Tcl 8.4 equivalent for the per-TMM part. Under 8.4 naming rules with `::static` an ordinary namespace: `event`, `abs`, `inproc` `0|INIT`; `dollar` `0|INIT,INIT,INIT`, on every TMM. Remove the variable afterwards by deleting the rule and reloading one whose `RULE_INIT` runs `unset static::bnq49`.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means. `static::` values set in `RULE_INIT` are read unchanged in events, procs and on every TMM.

## Still open

Nothing for 21.x.
