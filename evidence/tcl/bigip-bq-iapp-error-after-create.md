# iApp implementation: an error after `tmsh::create`

## Question

plan Q21: is an iApp implementation already transactional (does an error after a `tmsh::create` undo it)? Which `tmsh::` commands are refused between `tmsh::begin_transaction` and `tmsh::commit_transaction`? Does `tmsh::create` accept `replace-all-with`?

Filed under [tmsh-transactions](../bigip/questions/tmsh-transactions.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The implementation creates a pool, reports, then raises an uncaught `error`. `APPLIANCE` lines are `tmsh list` checks made after `execute-action definition` returned and before the service was deleted.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_ebcf73cd.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    create {tmsh::create ltm pool bnc_q21a}
    listed {llength [tmsh::get_config ltm pool bnc_q21a]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { bq_emit $bq_l "$bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
bq_emit done 1
error bnq21-abort-after-create
    }
    presentation {

    }
  } }
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, iApp implementation

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `execute-action definition`, lines the implementation appended to a file under `/var/tmp`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
CREATE rc=1 $ tmsh -q create sys application service bnc_aq_svc template /Common/bnc_aq⟦SPACE⟧
script did not successfully complete: (bnq21-abort-after-create
    while executing
"error bnq21-abort-after-create" line:14)
LOG(create) BQ|iapp|create|0|
LOG(create) BQ|iapp|listed|1|01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q21a) was not found.
LOG(create) BQ|iapp|done|1
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21a one-line
01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q21a) was not found.
rc=1
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_q21a one-line
01020036:3: The requested Pool (/Common/bnc_q21a) was not found.
rc=1
APPLIANCE $ tmsh -q list sys application service /Common/bnc_aq_svc.app/bnc_aq_svc strict-updates
01020036:3: The requested application instance (bnc_aq_svc.app/bnc_aq_svc) was not found.
rc=1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
