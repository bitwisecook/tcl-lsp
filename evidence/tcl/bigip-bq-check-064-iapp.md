# BIGIP-NAME-064: APL fields as Tcl variables in an iApp implementation (iApp implementation)

## Question

Under which names does an iApp implementation see an APL field `section.field`: `$::section__field`, the bare name, colon-run spellings? Is it a global variable?

`apl_name_to_tcl_var` and `tcl_var_to_apl_name` (`bigip-conf-rs/crates/bigip-conf/src/apl/variable_names.rs`) map `section.field` to `::section__field`; iApp diagnostics for undefined and unused fields depend on it. The mapping is a convention in the code, not a measurement (`experiments/name-handling/apl-source-variable-geometry/f5-questions.md`).

Filed under [bigip-name-064](../bigip/questions/bigip-name-064.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a64 {
  actions { definition {
    implementation {
        set bnc_id BIGIP-NAME-064
        set bnc_obs {
            abs    {set ::basic__addr}
            triple {set :::basic__addr}
            bare   {set basic__addr}
            dollar {set r "$::basic__addr,${::basic__addr}"}
            vars   {list [info vars ::basic__*] [info globals basic__*] [info locals basic__*]}
            where  {list [namespace which -variable ::basic__addr] [namespace exists ::basic] [namespace current] [info level]}
            inproc {proc ::bnq64p {} {return $::basic__addr}; set r [::bnq64p]; rename ::bnq64p {}; set r}
            absent {info exists ::basic__nosuch}
        }
        foreach {bnc_l bnc_s} $bnc_obs {
            set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
            set bnc_f [open /var/tmp/bnc_chk_6b89d576.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
        }
    }
    presentation {
        section basic {
            string addr
        }
    }
  } }
}
sys application service /Common/bnc_a64_svc {
  template /Common/bnc_a64
  variables { basic__addr { value ROOT } }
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
RUN rc=0
LOG BNC|BIGIP-NAME-064|iapp|abs|0|ROOT
LOG BNC|BIGIP-NAME-064|iapp|triple|0|ROOT
LOG BNC|BIGIP-NAME-064|iapp|bare|0|ROOT
LOG BNC|BIGIP-NAME-064|iapp|dollar|0|ROOT,ROOT
LOG BNC|BIGIP-NAME-064|iapp|vars|0|::basic__addr basic__addr {}
LOG BNC|BIGIP-NAME-064|iapp|where|0|::basic__addr 0 :: 0
LOG BNC|BIGIP-NAME-064|iapp|inproc|0|ROOT
LOG BNC|BIGIP-NAME-064|iapp|absent|0|0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
