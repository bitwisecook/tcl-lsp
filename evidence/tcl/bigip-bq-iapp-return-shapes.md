# iApp implementation: return shapes of the `tmsh::get_*` commands

## Question

plan Q23: what do `tmsh::get_config`, `tmsh::get_field_value`, `tmsh::get_field_names` and `tmsh::get_name` return (shape and quoting), and how does `$tmsh::argv` resolve from `script::run` when the script is run with arguments, including one with a space?

Filed under [tmsh-return-shapes](../bigip/questions/tmsh-return-shapes.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The same pool as the `cli script` case was created first (`members add { 192.0.2.11:80 192.0.2.12:8080 } description "two words"`). The implementation runs in `/Common/bnc_aq_svc.app`.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_d580cb1f.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    argv {list $tmsh::argc $tmsh::argv}
    get_config {tmsh::get_config ltm pool /Common/bnc_q23}
    get_name {tmsh::get_name [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0]}
    field_names {tmsh::get_field_names value [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0]}
    description {tmsh::get_field_value [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0] description}
    members {tmsh::get_field_value [lindex [tmsh::get_config ltm pool /Common/bnc_q23] 0] members}
    relative-from-app-folder {tmsh::get_config ltm pool bnc_q23}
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
CREATE rc=0 $ tmsh -q create sys application service bnc_aq_svc template /Common/bnc_aq⟦SPACE⟧
LOG(create) BQ|iapp|argv|0|0 {}
LOG(create) BQ|iapp|get_config|0|{ltm pool /Common/bnc_q23 { /     description "two words" /     members { /         /Common/192.0.2.11:http { /             address 192.0.2.11 /         } /         /Common/192.0.2.12:webcache { /             address 192.0.2.12 /         } /     } / }}
LOG(create) BQ|iapp|get_name|0|/Common/bnc_q23
LOG(create) BQ|iapp|field_names|0|description
LOG(create) BQ|iapp|description|0|"two words"
LOG(create) BQ|iapp|members|0|{members /Common/192.0.2.11:http { /     address 192.0.2.11 / }} {members /Common/192.0.2.12:webcache { /     address 192.0.2.12 / }}
LOG(create) BQ|iapp|relative-from-app-folder|1|01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q23) was not found.
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|argv|0|0 {}
LOG BQ|iapp|get_config|0|{ltm pool /Common/bnc_q23 { /     description "two words" /     members { /         /Common/192.0.2.11:http { /             address 192.0.2.11 /         } /         /Common/192.0.2.12:webcache { /             address 192.0.2.12 /         } /     } / }}
LOG BQ|iapp|get_name|0|/Common/bnc_q23
LOG BQ|iapp|field_names|0|description
LOG BQ|iapp|description|0|"two words"
LOG BQ|iapp|members|0|{members /Common/192.0.2.11:http { /     address 192.0.2.11 / }} {members /Common/192.0.2.12:webcache { /     address 192.0.2.12 / }}
LOG BQ|iapp|relative-from-app-folder|1|01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q23) was not found.
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
