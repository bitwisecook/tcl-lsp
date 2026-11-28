# BIGIP-NAME-016: Unique-prefix abbreviation of built-in subcommands (iApp implementation)

## Question

Are unique prefixes of built-in subcommand names accepted, and is an ambiguous prefix refused?

Selects `NativeNameProtocol::namespace_subcommand_prefix_input` and `interpreter_subcommand_input` (`rust/tcl-syntax/src/naming/native.rs`); the analyser must recognise `namespace cur` as `namespace current`.

Filed under [bigip-name-016](../bigip/questions/bigip-name-016.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the iApp implementation context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The check's `bnc_obs` run through the section 2.3 iApp wrapper, executed by creating the service with `tmsh create sys application service`. Deviation from the work order: each `BNC|` line is appended to a file under /var/tmp instead of `tmsh::log err`, because scriptd throttles that log after a few lines per invocation.

## Script

```tcl-visible
sys application template /Common/bnc_a16 {
  actions { definition {
    implementation {
set bnc_id BIGIP-NAME-016
set bnc_obs {
        string {string len abc}
        ns     {namespace cur}
        info   {info exi bnq16none}
        array  {array nam bnq16none}
        ambig  {catch {namespace e} m; string range $m 0 20}
}
set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
catch {uplevel #0 $bnc_w}
foreach {bnc_l bnc_s} $bnc_obs {
    set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    set bnc_f [open /var/tmp/bnc_chk_352b554b.out a]; puts $bnc_f "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"; close $bnc_f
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
CREATE rc=0 $ tmsh create sys application service bnc_a16_svc template /Common/bnc_a16
LOG(create) BNC|BIGIP-NAME-016|iapp|string|0|3
LOG(create) BNC|BIGIP-NAME-016|iapp|ns|0|::
LOG(create) BNC|BIGIP-NAME-016|iapp|info|0|0
LOG(create) BNC|BIGIP-NAME-016|iapp|array|0|
LOG(create) BNC|BIGIP-NAME-016|iapp|ambig|0|ambiguous option "e":
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
