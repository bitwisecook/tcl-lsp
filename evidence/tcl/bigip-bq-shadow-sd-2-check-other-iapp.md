# scriptd sequence 2: a different iApp template after the override

## Question

Shadowing of F5-provided commands outside TMM: does a proc, a command override (`iapp::is`, `tmsh::get_name`) or a global made by one scriptd execution persist into a later iApp implementation, iCall script or `cli script`? TMM keeps such changes in every interpreter after the rule is gone; the LSP needs to know whether scriptd-hosted code can leak the same way.

Filed under [tmm-command-shadowing](../bigip/questions/tmm-command-shadowing.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

This is step 2 of an ordered scriptd sequence (`shadow-sd-0` .. `shadow-sd-5`); step 1 defined the helper and overrides, step 5 ran after `bigstart restart scriptd`.

## Script

```tcl-visible
sys application template /Common/bnc_aq2 {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_a45b1f5c.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    helper {list [info commands ::bnq_sd_helper] [catch {::bnq_sd_helper} r] $r}
    iapp-is-proc {list [catch {info body ::iapp::is} b] [string range $b 0 40]}
    tmsh-get-name {list [catch {::tmsh::get_name x} r] $r}
    var {list [info exists ::bnq_sd_var] [expr {[info exists ::bnq_sd_var] ? $::bnq_sd_var : {}}]}
    pid {pid}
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
CREATE rc=0 $ tmsh -q create sys application service bnc_aq2_svc template /Common/bnc_aq2⟦SPACE⟧
LOG(create) BQ|iapp|helper|0|{} 1 {invalid command name "::bnq_sd_helper"}
LOG(create) BQ|iapp|iapp-is-proc|0|0 { /     set up_var [lindex $args 0] /     upva}
LOG(create) BQ|iapp|tmsh-get-name|0|1 {unexpected TCL object type}
LOG(create) BQ|iapp|var|0|0 {}
LOG(create) BQ|iapp|pid|0|16940
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|helper|0|{} 1 {invalid command name "::bnq_sd_helper"}
LOG BQ|iapp|iapp-is-proc|0|0 { /     set up_var [lindex $args 0] /     upva}
LOG BQ|iapp|tmsh-get-name|0|1 {unexpected TCL object type}
LOG BQ|iapp|var|0|0 {}
LOG BQ|iapp|pid|0|16940
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
