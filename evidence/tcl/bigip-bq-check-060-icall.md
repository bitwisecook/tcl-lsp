# BIGIP-NAME-060: Execution namespace and frame of tmsh-hosted scripts (iCall script)

## Question

In which namespace and at which call level do a cli script's `script::run`, an iApp implementation and an iCall script run, and where does a bare variable go?

`BigIpExecutionContext` distinguishes `TmshCliScript`, `IAppImplementation` and `ICallScript`; `VendorSourceNamePolicy::authored` (`rust/tcl-syntax/src/naming/vendor_source.rs`) gives each only source-level advice. The frame decides whether bare names are locals.

Filed under [bigip-name-060](../bigip/questions/bigip-name-060.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iCall script context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.4 iCall wrapper, fired with `tmsh generate sys icall event`. Deviation: lines go to a file under /var/tmp instead of `tmsh::log err` (scriptd throttling).

## Script

```tcl-visible
sys icall script /Common/bnc_i60 {
  definition {
set bnc_id BIGIP-NAME-060
set bnc_obs {
        ns    {list [namespace current] [namespace parent]}
        level {info level}
        frame {set bnq60l 1; list [info exists bnq60l] [info exists ::bnq60l] [info locals bnq60*] [info globals bnq60*]}
        ident {list [info exists ::tcl_patchLevel] [info patchlevel] [llength [info commands]]}
        clean {catch {unset bnq60l}; list}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_8d665129.out a]; puts $bnc_f "BNC|$bnc_id|icall|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
  }
}
sys icall handler triggered /Common/bnc_i60_h {
  script /Common/bnc_i60
  subscriptions { run { event-name BNC_I60 } }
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
LOAD rc=0
LOG BNC|BIGIP-NAME-060|icall|ns|0|:: {}
LOG BNC|BIGIP-NAME-060|icall|level|0|0
LOG BNC|BIGIP-NAME-060|icall|frame|0|1 1 {} bnq60l
LOG BNC|BIGIP-NAME-060|icall|ident|0|1 8.4.6 95
LOG BNC|BIGIP-NAME-060|icall|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
