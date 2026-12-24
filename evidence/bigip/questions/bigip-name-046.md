# BIGIP-NAME-046: Which target spellings does `call` accept: bare, `rule::proc`, `/partition/rule::proc`, a Tcl-rooted `::rule::proc`, a computed target?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-046
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The `call` spec gives its first argument `ArgRole::Name`; the resolver must know which spellings name a rule proc and which are refused (`rust/tcl-registry/src/commands/irules/call.rs`, `bigip-conf-tree-rs/crates/bigip-conf-tree` object-name policies in `docs/design/contracts/bigip-object-name-resolution.md`).

## What is needed

Which target spellings does `call` accept: bare, `rule::proc`, `/partition/rule::proc`, a Tcl-rooted `::rule::proc`, a computed target?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0]]. Lines: BNC\|BIGIP-NAME-046\|tmm0\|abs\|0\|PROVIDER x; BNC\|BIGIP-NAME-046\|tmm0\|bare\|0\|CALLER x; BNC\|BIGIP-NAME-046\|tmm0\|computed\|0\|PROVIDER {a b}; BNC\|BIGIP-NAME-046\|tmm0\|missing\|1\|proc bnq46none not found (line 1) /     invoked from within / "call bnc_p46::bnq46none" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"; BNC\|BIGIP-NAME-046\|tmm0\|norule\|1\|proc bnq46id not found (line 1) /     invoked from within / "call bnc_none46::bnq46id" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s"; BNC\|BIGIP-NAME-046\|tmm0\|rel\|0\|PROVIDER x; BNC\|BIGIP-NAME-046\|tmm0\|selfrel\|0\|CALLER x; BNC\|BIGIP-NAME-046\|tmm0\|tclabs\|1\|proc ::bnc_p46::bnq46id - invalid namespace (line 1) /     invoked from within / "call ::bnc_p46::bnq46id x" /     ("eval" body line 1) /     invoked from within / "eval $bnc_s" | [check-046-tmm](../../tcl/bigip-bq-check-046-tmm.md) |

All evidence files for this question:

- [check-046-tmm](../../tcl/bigip-bq-check-046-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-046:

````markdown
#### BIGIP-NAME-046 — `call` name forms across iRules

- **Question.** Which target spellings does `call` accept: bare, `rule::proc`, `/partition/rule::proc`, a Tcl-rooted `::rule::proc`, a computed target?
- **Why the toolchain needs it.** The `call` spec gives its first argument `ArgRole::Name`; the resolver must know which spellings name a rule proc and which are refused (`rust/tcl-registry/src/commands/irules/call.rs`, `bigip-conf-tree-rs/crates/bigip-conf-tree` object-name policies in `docs/design/contracts/bigip-object-name-resolution.md`).
- **Environments.** TMM `RULE_INIT` (two rules; load the provider first).
- **Already on record.** 21.1.0.1 (build 0.0.26 for the r2286 runs): bare name selects the calling rule's proc; `rule::proc` resolves at the caller's partition root; `/partition/[folder/]rule::proc` reaches the named rule; `::rule::proc` fails with `… - invalid namespace`; a rule in a folder is not found by leaf name; computed targets behave like literal ones (`docs/design/analysis/name-resolution-proofs/bigip-procedure-owner-route.md`; `evidence/tcl/bigip-log-nh20261012native1-*.md`, `…native2-*.md`, `…pat1-*.md`).

Provider and caller:

```tcl
ltm rule /Common/bnc_p46 {
proc bnq46id {args} { return [list PROVIDER $args] }
}
ltm rule /Common/bnc_r46 {
proc bnq46id {args} { return [list CALLER $args] }
when RULE_INIT {
    set bnc_id BIGIP-NAME-046
    set bnc_obs {
        bare     {call bnq46id x}
        rel      {call bnc_p46::bnq46id x}
        abs      {call /Common/bnc_p46::bnq46id x}
        tclabs   {call ::bnc_p46::bnq46id x}
        selfrel  {call bnc_r46::bnq46id x}
        computed {set t /Common/bnc_p46::bnq46id; call $t {a b}}
        missing  {call bnc_p46::bnq46none}
        norule   {call bnc_none46::bnq46id}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

**Expected.** No Tcl 8.4 equivalent. From the 21.1.0.1 measurements: `bare` `0|CALLER x`; `rel`, `abs` `0|PROVIDER x`; `tclabs` `1|proc ::bnc_p46::bnq46id - invalid namespace …`; `selfrel` `0|CALLER x`; `computed` `0|PROVIDER {{a b}}`; `missing` and `norule` `1|proc … not found …`. Delete the caller before the provider: a literal cross-rule `call` creates a configuration dependency.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
