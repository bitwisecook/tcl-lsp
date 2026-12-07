# scriptd state after the nativeproc1 runs (iApp implementation)

## Question

Is `proc` in this context the native Tcl command or a Tcl procedure wrapping it, and if it is a wrapper, which namespace does a bare `proc name` inside `namespace eval ::ns { … }` create its command in? With the native command restored (`rename ::proc ::bnc6_f5_proc; rename ::_proc ::proc`), does the same definition land in `::ns`?

This decides why `package require tcltest` fails or half-loads in the scriptd contexts (`can't read "debug"`, `invalid command name "ProcessCmdLineArgs"`): tcltest defines its commands with bare `proc` inside `namespace eval tcltest`. For the LSP it decides where a bare `proc` in a namespace body defines its command in tmsh `cli script`, iApp and iCall code. The result is for this release and these contexts only.

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md).

## Assumptions

Run on 2026-12-07 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

Run after all `nativeproc1` cases had finished in the iApp and iCall contexts. It reports whether a later execution in the same context still sees tcltest, the restored native `proc`, or names the cases created (`::isolated`, `::nh`, `::bnc6_*`). It is a cleanup and persistence record, not an answer.

## Script

```tcl-visible
sys application template /Common/bnc6_np_chk_a {
  actions { definition {
    implementation {
proc bq_emit {label value} { regsub -all {[\r\n]+} $value { / } value; set f [open /var/tmp/bnc_bq_52236950.out a]; puts $f "BQ|iapp|$label|$value"; close $f }
set bq_obs {
    state {list [package provide tcltest] [namespace exists ::tcltest] [llength [info procs ::proc]] [info commands ::bnc6_*] [info commands ::isolated] [namespace exists ::nh]}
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
CREATE rc=0 $ tmsh -q create sys application service bnc6_np_chk_a_svc template /Common/bnc6_np_chk_a⟦SPACE⟧
LOG(create) BQ|iapp|state|0|{} 0 1 {} {} 0
LOG(create) BQ|iapp|done|1
RUN rc=0
LOG BQ|iapp|state|0|{} 0 1 {} {} 0
LOG BQ|iapp|done|1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
