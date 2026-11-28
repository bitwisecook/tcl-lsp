# `cli script`: commands inside a transaction

## Question

plan Q21: is an iApp implementation already transactional (does an error after a `tmsh::create` undo it)? Which `tmsh::` commands are refused between `tmsh::begin_transaction` and `tmsh::commit_transaction`? Does `tmsh::create` accept `replace-all-with`?

Filed under [tmsh-transactions](../bigip/questions/tmsh-transactions.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Every step runs under `catch`; the pools are deleted by the script and again by the driver.

## Script

```tcl-visible
cli script /Common/bnc_cq {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|cli|$label|$value" }
proc script::run {} {
set bq_obs {
    begin {tmsh::begin_transaction}
    create {tmsh::create ltm pool bnc_q21b}
    get_config-in-tx {llength [tmsh::get_config ltm pool bnc_q21b]}
    list-in-tx {tmsh::list ltm pool bnc_q21b}
    modify-in-tx {tmsh::modify ltm pool bnc_q21b description in-tx}
    show-in-tx {tmsh::show sys version}
    nested-begin {tmsh::begin_transaction}
    commit {tmsh::commit_transaction}
    after-commit {llength [tmsh::get_config ltm pool bnc_q21b]}
    replace-all-with {tmsh::create {ltm pool bnc_q21c members replace-all-with { 192.0.2.10:80 { address 192.0.2.10 } }}}
    replace-read {tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q21c members] 0] members}
    cancel-begin {tmsh::begin_transaction}
    cancel-create {tmsh::create ltm pool bnc_q21d}
    cancel {tmsh::cancel_transaction}
    after-cancel {llength [tmsh::get_config ltm pool bnc_q21d]}
    cleanup {foreach p {bnc_q21b bnc_q21c bnc_q21d} {catch {tmsh::delete ltm pool $p}}; list}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { bq_emit $bq_l "$bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
bq_emit done 1
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, tmsh `cli script`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh run cli script`, standard output
- Exit status: decoded below
- Standard output: decoded below
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
RUN rc=0
OUT BQ|cli|begin|0|
OUT BQ|cli|create|0|
OUT BQ|cli|get_config-in-tx|1|the "get_config" command may not be used during an active transaction
OUT BQ|cli|list-in-tx|1|the "list" command may not be used during an active transaction
OUT BQ|cli|modify-in-tx|0|
OUT BQ|cli|show-in-tx|1|the "show" command may not be used during an active transaction
OUT BQ|cli|nested-begin|1|there is already an active transaction
OUT BQ|cli|commit|0|
OUT BQ|cli|after-commit|0|1
OUT BQ|cli|replace-all-with|0|
OUT BQ|cli|replace-read|0|{members 192.0.2.10:http { /     address 192.0.2.10 /     app-service none /     connection-limit 0 /     delay-timeout 0 /     description none /     dynamic-ratio 1 /     ephemeral false /     fqdn.autopopulate disabled /     fqdn.name none /     inherit-profile enabled /     logging disabled /     monitor default /     priority-group 0 /     rate-limit disabled /     ratio 1 /     session user-enabled /     state unchecked /     metadata none /     profiles none / }}
OUT BQ|cli|cancel-begin|0|
OUT BQ|cli|cancel-create|0|
OUT BQ|cli|cancel|0|
OUT BQ|cli|after-cancel|1|01020036:3: The requested Pool (/Common/bnc_q21d) was not found.
OUT BQ|cli|cleanup|0|
OUT BQ|cli|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
