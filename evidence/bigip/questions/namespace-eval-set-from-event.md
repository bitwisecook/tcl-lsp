# Does an unqualified `set` inside `namespace eval` from an event body create a namespace variable (BIGIP-NAME-051)?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-051 and section 6 item 5
- **Waiting on it:** the naming layer's TMM variable recipe
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

An earlier run (`namespace-captured-prefix`) found no namespace variable, contradicting 8.4.

## What is needed

The check's five observations in `RULE_INIT` and `HTTP_REQUEST`.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT, HTTP_REQUEST | `confound` `0 0 0 0`, `create` `1 0 0`, `declared` `1 0`, `reread` `1 0 1`: the 8.4 answer in both events; `namespace current` in the eval is `::bnq51`. | [name-051-namespace-eval-set-rule-init](../../tcl/bigip-bq-name-051-namespace-eval-set-rule-init.md) · [name-051-namespace-eval-set-http-request](../../tcl/bigip-bq-name-051-namespace-eval-set-http-request.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Reconciliation: the exact `namespace-captured-prefix` operation succeeds (`local {a b} {{c d}}`) by `eval` and by `uplevel #0`; with a global `prefix` set first it fails exactly as on 2026-10-12 (`can't read "::bnq51r::prefix"`). | [name-051-reconcile-exact2](../../tcl/bigip-bq-name-051-reconcile-exact2.md) |

All evidence files for this question:

- [check-051-tclsh84](../../tcl/bigip-bq-check-051-tclsh84.md)
- [check-051-tmm](../../tcl/bigip-bq-check-051-tmm.md)
- [name-051-namespace-eval-set-http-request](../../tcl/bigip-bq-name-051-namespace-eval-set-http-request.md)
- [name-051-namespace-eval-set-rule-init](../../tcl/bigip-bq-name-051-namespace-eval-set-rule-init.md)
- [name-051-reconcile-exact2](../../tcl/bigip-bq-name-051-reconcile-exact2.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 5:

```markdown
5. **The TMM `namespace eval … set` result** (BIGIP-NAME-051) contradicts 8.4
   and has no explanation yet. Does it block using the 8.4 variable recipe for
   iRules?
```

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-051:

````markdown
#### BIGIP-NAME-051 — `namespace eval` plus `set` from an event frame

- **Question.** When evaluated from an event body (not through `uplevel #0`), does an unqualified `set` of a new variable inside `namespace eval` create a namespace variable?
- **Why the toolchain needs it.** Tcl 8.4 creates the variable in the namespace (`variable_resolution_vectors.txt`, creation rows). An earlier TMM measurement did not find it there; the cause is not identified, and the naming layer currently has no TMM rule for it.
- **Environments.** TMM `RULE_INIT`; repeat in `HTTP_REQUEST` with the §2.1 traffic wrapper.
- **Already on record.** 21.1.0.1 TMM (RULE_INIT, proc, HTTP_REQUEST): after `namespace eval ::nh {set prefix …}`, `$::nh::prefix` was `no such variable`, while on-box tclsh 8.4.13 and 8.5.13 created it (`namespace-captured-prefix`: `evidence/tcl/bigip-log-nh20261012exact2-tmm-RULE_INIT-10.md` and `evidence/tcl/bigip-nh20261012stock2-stock-8.4-namespace-captured-prefix.md`). A pre-existing global of the same name would explain it under 8.4 rules; the `confound` line tests that.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-051
    set bnc_obs {
        confound {list [info exists ::bnq51v] [info exists bnq51v] [info exists ::prefix] [info exists prefix]}
        create   {namespace eval ::bnq51 {set bnq51v 1}; list [info exists ::bnq51::bnq51v] [info exists ::bnq51v] [info exists bnq51v]}
        declared {namespace eval ::bnq51 {variable bnq51w 1}; list [info exists ::bnq51::bnq51w] [info exists bnq51w]}
        reread   {namespace eval ::bnq51 {list [info exists bnq51v] [catch {set bnq51v} m] $m}}
        clean    {catch {unset bnq51v}; catch {unset ::bnq51v}; list}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `confound` | `0` `0 0 0 0` | S (clean tclsh at the global level) | same |
| `create` | `0` `1 0 0` | V-var; T84 (`namespace-captured-prefix` on tclsh 8.4.13) | same |
| `declared` | `0` `1 0` | V-var | same |
| `reread` | `0` `1 0 1` | S | same |
| `clean` | `0`, empty | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

TMM follows Tcl 8.4: `set` inside `namespace eval` writes an existing global of the same name, otherwise creates the namespace variable. The 2026-10-12 `namespace-captured-prefix` failure reproduces only when a global `prefix` exists first; TMM interpreters persist across rules, so a global left by an earlier probe explains it. The 8.4 recipe applies, but TMM's persistent globals make the outcome depend on what other rules have set.

## Still open

Nothing for 21.x.
