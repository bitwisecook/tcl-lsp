# `cli script`: return shapes of the `tmsh::get_*` commands and `tmsh::argv`

## Question

plan Q23: what do `tmsh::get_config`, `tmsh::get_field_value`, `tmsh::get_field_names` and `tmsh::get_name` return (shape and quoting), and how does `$tmsh::argv` resolve from `script::run` when the script is run with arguments, including one with a space?

Filed under [tmsh-return-shapes](../bigip/questions/tmsh-return-shapes.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Before the run the driver created `tmsh -q create ltm pool /Common/bnc_q23 members add { 192.0.2.11:80 192.0.2.12:8080 } description "two words"`. The script was run with `tmsh run cli script /Common/bnc_cq alpha {two words} gamma`.

## Script

```tcl-visible
cli script /Common/bnc_cq {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; puts "BQ|cli|$label|$value" }
proc script::run {} {
set bq_obs {
    argv {list $tmsh::argc $tmsh::argv [llength $tmsh::argv]}
    get_config {tmsh::get_config ltm pool bnc_q23}
    get_config-llength {llength [tmsh::get_config ltm pool bnc_q23]}
    get_config-all-props {tmsh::get_config ltm pool bnc_q23 all-properties}
    get_name {tmsh::get_name [lindex [tmsh::get_config ltm pool bnc_q23] 0]}
    get_type {tmsh::get_type [lindex [tmsh::get_config ltm pool bnc_q23] 0]}
    field_names {tmsh::get_field_names value [lindex [tmsh::get_config ltm pool bnc_q23] 0]}
    field_names_nested {tmsh::get_field_names nested [lindex [tmsh::get_config ltm pool bnc_q23] 0]}
    description {tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q23] 0] description}
    members {tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q23] 0] members}
    member-names {set out {}; foreach m [tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q23] 0] members] { lappend out [tmsh::get_name $m] }; set out}
    missing-field {tmsh::get_field_value [lindex [tmsh::get_config ltm pool bnc_q23] 0] no-such-field}
    missing-object {tmsh::get_config ltm pool bnc_q23_absent}
    partition-path {tmsh::get_name [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0]}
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
OUT BQ|cli|argv|0|7 {/Common/bnc_cq alpha \{ two words \} gamma} 7
OUT BQ|cli|get_config|0|{ltm pool bnc_q23 { /     description "two words" /     members { /         192.0.2.11:http { /             address 192.0.2.11 /         } /         192.0.2.12:webcache { /             address 192.0.2.12 /         } /     } / }}
OUT BQ|cli|get_config-llength|0|1
OUT BQ|cli|get_config-all-props#0|0|{ltm pool bnc_q23 { /     allow-nat yes /     allow-snat yes /     app-service none /     autoscale-group-id none /     description "two words" /     gateway-failsafe-device none /     ignore-persisted-weight disabled /     ip-tos-to-client pass-through /     ip-tos-to-server pass-through /     link-qos-to-client pass-through /     link-qos-to-server pass-through /     load-balancing-mode round-robin /     members { /         192.0.2.11:http { /             address 192.0.2.11 /             app-service none /             connection-limit 0 /             delay-timeout 0 /             description none /             dynamic-ratio 1 /             ephemeral false /             fqdn.autopopulate disabled /             fqdn.name none /⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧⟦SPACE⟧
OUT BQ|cli|get_config-all-props#1|0|  inherit-profile enabled /             logging disabled /             monitor default /             priority-group 0 /             rate-limit disabled /             ratio 1 /             session user-enabled /             state unchecked /             metadata none /             profiles none /         } /         192.0.2.12:webcache { /             address 192.0.2.12 /             app-service none /             connection-limit 0 /             delay-timeout 0 /             description none /             dynamic-ratio 1 /             ephemeral false /             fqdn.autopopulate disabled /             fqdn.name none /             inherit-profile enabled /             logging disabled /             monitor default /             priority
OUT BQ|cli|get_config-all-props#2|0|-group 0 /             rate-limit disabled /             ratio 1 /             session user-enabled /             state unchecked /             metadata none /             profiles none /         } /     } /     metadata none /     min-active-members 0 /     min-up-members 0 /     min-up-members-action failover /     min-up-members-checking disabled /     monitor none /     partition Common /     profiles none /     queue-depth-limit 0 /     queue-on-connection-limit disabled /     queue-time-limit 0 /     reselect-tries 0 /     service-down-action none /     slow-ramp-time 10 / }}
OUT BQ|cli|get_name|0|bnc_q23
OUT BQ|cli|get_type|0|ltm pool
OUT BQ|cli|field_names|0|description
OUT BQ|cli|field_names_nested|0|members
OUT BQ|cli|description|0|"two words"
OUT BQ|cli|members|0|{members 192.0.2.11:http { /     address 192.0.2.11 / }} {members 192.0.2.12:webcache { /     address 192.0.2.12 / }}
OUT BQ|cli|member-names|0|192.0.2.11:http 192.0.2.12:webcache
OUT BQ|cli|missing-field|1|field not present: "no-such-field"
OUT BQ|cli|missing-object|1|01020036:3: The requested Pool (/Common/bnc_q23_absent) was not found.
OUT BQ|cli|partition-path|0|bnc_q23
OUT BQ|cli|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
