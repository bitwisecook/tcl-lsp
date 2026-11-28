# iApp implementation: an error after `tmsh::create` on a re-run of an existing service

## Question

plan Q21: is an iApp implementation already transactional (does an error after a `tmsh::create` undo it)? Which `tmsh::` commands are refused between `tmsh::begin_transaction` and `tmsh::commit_transaction`? Does `tmsh::create` accept `replace-all-with`?

Filed under [tmsh-transactions](../bigip/questions/tmsh-transactions.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The service is created with `main__mode` = `ok`, which creates `bnc_q21_ok` and succeeds. Changing the variable to `fail` re-runs the implementation, which creates `bnc_q21_fail` and then raises an uncaught `error`; the variable change alone and then `execute-action definition` are tried in turn. `APPLIANCE` lines run in order after creation; `LOG(after)` lines are what the implementation wrote during the preceding `APPLIANCE` command.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_06aa83f7.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    mode {set ::main__mode}
    create {tmsh::create ltm pool bnc_q21_$::main__mode}
    visible {llength [tmsh::get_config ltm pool bnc_q21_$::main__mode]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { bq_emit $bq_l "$bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
bq_emit done 1
if {$::main__mode eq "fail"} { error bnq21-abort-after-create }
    }
    presentation {
section main {
  string mode
}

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
CREATE rc=0 $ tmsh -q create sys application service bnc_aq_svc template /Common/bnc_aq variables add { main__mode { value ok } }
LOG(create) BQ|iapp|mode|0|ok
LOG(create) BQ|iapp|create|0|
LOG(create) BQ|iapp|visible|1|01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q21_ok) was not found.
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|mode|0|ok
LOG BQ|iapp|create|0|
LOG BQ|iapp|visible|0|1
LOG BQ|iapp|done|1
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21_ok one-line
ltm pool bnc_aq_svc.app/bnc_q21_ok { app-service /Common/bnc_aq_svc.app/bnc_aq_svc }
rc=0
APPLIANCE $ tmsh -q modify sys application service /Common/bnc_aq_svc.app/bnc_aq_svc variables replace-all-with { main__mode { value fail } }
rc=0
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21_fail one-line
01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q21_fail) was not found.
rc=1
APPLIANCE $ tmsh -q modify sys application service /Common/bnc_aq_svc.app/bnc_aq_svc execute-action definition
script did not successfully complete: (bnq21-abort-after-create
    while executing
"error bnq21-abort-after-create "
    invoked from within
"if {$::main__mode eq "fail"} { error bnq21-abort-after-create }" line:15)
rc=1
LOG(after) BQ|iapp|mode|0|fail
LOG(after) BQ|iapp|create|0|
LOG(after) BQ|iapp|visible|1|01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q21_fail) was not found.
LOG(after) BQ|iapp|done|1
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21_fail one-line
01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q21_fail) was not found.
rc=1
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q21_ok one-line
ltm pool bnc_aq_svc.app/bnc_q21_ok { app-service /Common/bnc_aq_svc.app/bnc_aq_svc }
rc=0
APPLIANCE $ tmsh -q list sys application service /Common/bnc_aq_svc.app/bnc_aq_svc variables
sys application service bnc_aq_svc.app/bnc_aq_svc {
    variables {
        main__mode {
            encrypted no
            value fail
        }
    }
}
rc=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
