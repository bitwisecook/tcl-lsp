# F5 question: original-formal-name-source: iCall

## Question

`experiments/name-handling/f5/questions/original-formal-name-source.md`: what exact decoded parameter names does `info args` report for each quoted, defaulted or escaped formal-list form, and does a repeated definition affect only the current command?

Filed under [original-formal-name-source](../bigip/questions/original-formal-name-source.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The finite source is the probe the question file named, recovered from git history; it runs unchanged except that `puts [list ...]` became the context's emitter `bq_emit out [list ...]`.

## Script

```tcl-visible
sys icall script /Common/bnc_iq {
  definition {
set bq_p {proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_59a37bb7.out a]; puts $f "BQ|icall|$label|$value"; close $f }}
eval $bq_p
set bq_e bq_emit
proc p {first {"as" ""} {third value}} {return FIRST}
$bq_e out [list defaults_and_quoted [info args p]]
proc p "other {last default}" {return SECOND}
$bq_e out [list quoted_parent [info args p]]
proc p "first\x20second" {return VALUE}
$bq_e out [list escaped_parent [info args p]]
proc p {"as" value extra} {return 1}
$bq_e out [list quoted_marker [info args p]]

$bq_e done 1
  }
}
sys icall handler triggered /Common/bnc_iq_h {
  script /Common/bnc_iq
  subscriptions { run { event-name BNC_IQ_168A43 } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iCall script

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh generate sys icall event`, lines the script appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=1 01070734:3: Configuration error: ERROR iCall Script - /Common/bnc_iq: set bq_p {proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_59a37bb7.out a]; puts $f "BQ|icall|$label|$value"; close $f }}
eval $bq_p
set bq_e bq_emit
proc p {first {"as" ""} {third value}} {return FIRST}
$bq_e out [list defaults_and_quoted [info args p]]
proc p "other {last default}" {return SECOND}
$bq_e out [list quoted_parent [info args p]]
proc p "first\x20second" {return VALUE}
$bq_e out [list escaped_parent [info args p]]
proc p {"as" value extra} {return 1}
$bq_e out [list quoted_marker [info args p]]

$bq_e done 1:4: error: [proc ::p redefines proc ::p on line 6][proc p {first {"as" ""} {third value}} {return FIRST}]
set bq_p {proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_59a37bb7.out a]; puts $f "BQ|icall|$label|$value"; close $f }}
eval $bq_p
set bq_e bq_emit
proc p {first {"as" ""} {third value}} {return FIRST}
$bq_e out [list⟦SPACE⟧
Unexpected Error: Loading configuration process failed.
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
