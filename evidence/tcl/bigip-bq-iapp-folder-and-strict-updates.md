# iApp implementation: where created objects land, and `strict-updates`

## Question

plan Q25: in which folder do objects that an iApp implementation creates land, and how does the service's `strict-updates` setting affect a later `tmsh modify` of such an object from outside the implementation?

Filed under [iapp-folders-strict-updates](../bigip/questions/iapp-folders-strict-updates.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

`APPLIANCE` lines ran in order after `execute-action definition`, before the service was deleted; the service was created with the template default for `strict-updates`.

## Script

```tcl-visible
sys application template /Common/bnc_aq {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_a1050cd4.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    app_path {list $tmsh::app_name $tmsh::app_name_path [tmsh::pwd]}
    create {tmsh::create {ltm pool bnc_q25 members add { 192.0.2.14:80 }}}
    abs-create {tmsh::create ltm pool /Common/bnc_q25abs}
    where {tmsh::get_name [lindex [tmsh::get_config ltm pool bnc_q25] 0]}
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
LOG(create) BQ|iapp|app_path|0|bnc_aq_svc /Common/bnc_aq_svc.app/bnc_aq_svc /Common/bnc_aq_svc.app
LOG(create) BQ|iapp|create|0|
LOG(create) BQ|iapp|abs-create|0|
LOG(create) BQ|iapp|where|1|01020036:3: The requested Pool (/Common/bnc_aq_svc.app/bnc_q25) was not found.
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|app_path|0|bnc_aq_svc /Common/bnc_aq_svc.app/bnc_aq_svc /Common/bnc_aq_svc.app
LOG BQ|iapp|create|0|
LOG BQ|iapp|abs-create|0|
LOG BQ|iapp|where|0|bnc_q25
LOG BQ|iapp|done|1
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q25 one-line
ltm pool bnc_aq_svc.app/bnc_q25 { app-service /Common/bnc_aq_svc.app/bnc_aq_svc members { 192.0.2.14:http { address 192.0.2.14 app-service /Common/bnc_aq_svc.app/bnc_aq_svc } } }
APPLIANCE $ tmsh -q list ltm pool /Common/bnc_q25abs one-line
ltm pool bnc_q25abs { app-service /Common/bnc_aq_svc.app/bnc_aq_svc }
APPLIANCE $ tmsh -q list sys application service /Common/bnc_aq_svc.app/bnc_aq_svc strict-updates
sys application service bnc_aq_svc.app/bnc_aq_svc {
    strict-updates enabled
}
APPLIANCE $ tmsh -q modify ltm pool /Common/bnc_aq_svc.app/bnc_q25 description outside-strict
010715bc:3: The application service (/Common/bnc_aq_svc.app/bnc_aq_svc) has strict updates enabled, the object (Pool /Common/bnc_aq_svc.app/bnc_q25) must be updated using an application management interface.
APPLIANCE $ tmsh -q modify sys application service /Common/bnc_aq_svc.app/bnc_aq_svc strict-updates disabled

APPLIANCE $ tmsh -q modify ltm pool /Common/bnc_aq_svc.app/bnc_q25 description outside-nonstrict

APPLIANCE $ tmsh -q list ltm pool /Common/bnc_aq_svc.app/bnc_q25 description
ltm pool bnc_aq_svc.app/bnc_q25 {
    description outside-nonstrict
}
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
