# Repair of `::proc` in TMM after the wrapper probe (TMM `RULE_INIT`)

## Question

Is `proc` in this context the native Tcl command or a Tcl procedure wrapping it, and if it is a wrapper, which namespace does a bare `proc name` inside `namespace eval ::ns { … }` create its command in? With the native command restored (`rename ::proc ::bnc6_f5_proc; rename ::_proc ::proc`), does the same definition land in `::ns`?

This decides why `package require tcltest` fails or half-loads in the scriptd contexts (`can't read "debug"`, `invalid command name "ProcessCmdLineArgs"`): tcltest defines its commands with bare `proc` inside `namespace eval tcltest`. For the LSP it decides where a bare `proc` in a namespace body defines its command in tmsh `cli script`, iApp and iCall code. The result is for this release and these contexts only.

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md).

## Assumptions

Run on 2026-12-07 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Run right after `bigip-bq-nativeproc-wrapper-tmm`, which left `::proc` renamed to `::bnc6_f5_proc` in every TMM interpreter (TMM has no `::_proc`, so only the first of the two renames ran). This rule shows that state and renames the command back. It is a cleanup record, not an answer.

## Script

```tcl-visible
ltm rule /Common/bnc6_np_fix {
when RULE_INIT {
set bq_obs {
    state {list [info commands ::proc] [info commands ::bnc6_*]}
    repair {if {[llength [info commands ::bnc6_f5_proc]] && ![llength [info commands ::proc]]} {rename ::bnc6_f5_proc ::proc; set r repaired} else {set r none}; list $r [info commands ::proc] [info commands ::bnc6_*]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l| $bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l#$bq_i|$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
log local0. "BQ|tmm[TMM::cmp_unit]|done|1"
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM `RULE_INIT`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: rule load, `log local0.` lines in `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BQ|tmm0|done|1
LOG BQ|tmm0|repair| 0|repaired ::proc {}
LOG BQ|tmm0|state| 0|{} ::bnc6_f5_proc
LOG BQ|tmm1|done|1
LOG BQ|tmm1|repair| 0|repaired ::proc {}
LOG BQ|tmm1|state| 0|{} ::bnc6_f5_proc
LOG BQ|tmm2|done|1
LOG BQ|tmm2|repair| 0|repaired ::proc {}
LOG BQ|tmm2|state| 0|{} ::bnc6_f5_proc
LOG BQ|tmm3|done|1
LOG BQ|tmm3|repair| 0|repaired ::proc {}
LOG BQ|tmm3|state| 0|{} ::bnc6_f5_proc
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.

## Follow-up

After all probes on the unit finished, TMM was restarted with `bigstart restart tmm` at 14:36:20 PST on 2026-12-07 (appliance time), as the lab notes require after a probe that changes TMM interpreter state. TMM came back Active (new pid, 20 starts).
