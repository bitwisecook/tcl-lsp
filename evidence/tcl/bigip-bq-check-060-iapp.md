# BIGIP-NAME-060: Execution namespace and frame of tmsh-hosted scripts (iApp implementation)

## Question

In which namespace and at which call level do a cli script's `script::run`, an iApp implementation and an iCall script run, and where does a bare variable go?

`BigIpExecutionContext` distinguishes `TmshCliScript`, `IAppImplementation` and `ICallScript`; `VendorSourceNamePolicy::authored` (`rust/tcl-syntax/src/naming/vendor_source.rs`) gives each only source-level advice. The frame decides whether bare names are locals.

Filed under [bigip-name-060](../bigip/questions/bigip-name-060.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a60 {
  actions { definition {
    implementation {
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
    set bnc_f [open /var/tmp/bnc_chk_3ef583bf.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
}
catch {uplevel #0 $bnc_w}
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
CREATE rc=0 $ tmsh create sys application service bnc_a60_svc template /Common/bnc_a60
LOG(create) BNC|BIGIP-NAME-060|iapp|ns|0|:: {}
LOG(create) BNC|BIGIP-NAME-060|iapp|level|0|0
LOG(create) BNC|BIGIP-NAME-060|iapp|frame|0|1 1 {} bnq60l
LOG(create) BNC|BIGIP-NAME-060|iapp|ident|0|1 8.4.6 95
LOG(create) BNC|BIGIP-NAME-060|iapp|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
