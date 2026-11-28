# BIGIP-NAME-060: Execution namespace and frame of tmsh-hosted scripts (tmsh `cli script`)

## Question

In which namespace and at which call level do a cli script's `script::run`, an iApp implementation and an iCall script run, and where does a bare variable go?

`BigIpExecutionContext` distinguishes `TmshCliScript`, `IAppImplementation` and `ICallScript`; `VendorSourceNamePolicy::authored` (`rust/tcl-syntax/src/naming/vendor_source.rs`) gives each only source-level advice. The frame decides whether bare names are locals.

Filed under [bigip-name-060](../bigip/questions/bigip-name-060.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the tmsh `cli script` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the work order's section 2.2 `cli script` wrapper (mode as in the check), executed with `tmsh run cli script`.

## Script

```tcl-visible
cli script /Common/bnc_c60 {
proc script::run {} {
    set bnc_id BIGIP-NAME-060
    set bnc_obs {
        ns    {list [namespace current] [namespace parent]}
        level {info level}
        frame {set bnq60l 1; list [info exists bnq60l] [info exists ::bnq60l] [info locals bnq60*] [info globals bnq60*]}
        ident {list [info exists ::tcl_patchLevel] [info patchlevel] [llength [info commands]]}
        clean {catch {unset bnq60l}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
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
OUT BNC|BIGIP-NAME-060|cli|ns|0|::script ::
OUT BNC|BIGIP-NAME-060|cli|level|0|1
OUT BNC|BIGIP-NAME-060|cli|frame|0|1 0 bnq60l {}
OUT BNC|BIGIP-NAME-060|cli|ident|0|1 8.4.6 95
OUT BNC|BIGIP-NAME-060|cli|clean|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
