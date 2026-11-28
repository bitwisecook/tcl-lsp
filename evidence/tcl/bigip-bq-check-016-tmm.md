# BIGIP-NAME-016: Unique-prefix abbreviation of built-in subcommands (TMM `RULE_INIT`)

## Question

Are unique prefixes of built-in subcommand names accepted, and is an ambiguous prefix refused?

Selects `NativeNameProtocol::namespace_subcommand_prefix_input` and `interpreter_subcommand_input` (`rust/tcl-syntax/src/naming/native.rs`); the analyser must recognise `namespace cur` as `namespace current`.

Filed under [bigip-name-016](../bigip/questions/bigip-name-016.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r16 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-016
    set bnc_obs {
        string {string len abc}
        ns     {namespace cur}
        info   {info exi bnq16none}
        array  {array nam bnq16none}
        ambig  {catch {namespace e} m; string range $m 0 20}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM `RULE_INIT`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: rule load, `log local0.` lines in `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BNC|BIGIP-NAME-016|tmm0|ambig|0|ambiguous option "e":
LOG BNC|BIGIP-NAME-016|tmm0|array|0|
LOG BNC|BIGIP-NAME-016|tmm0|info|0|0
LOG BNC|BIGIP-NAME-016|tmm0|ns|0|::
LOG BNC|BIGIP-NAME-016|tmm0|string|0|3
LOG BNC|BIGIP-NAME-016|tmm1|ambig|0|ambiguous option "e":
LOG BNC|BIGIP-NAME-016|tmm1|array|0|
LOG BNC|BIGIP-NAME-016|tmm1|info|0|0
LOG BNC|BIGIP-NAME-016|tmm1|ns|0|::
LOG BNC|BIGIP-NAME-016|tmm1|string|0|3
LOG BNC|BIGIP-NAME-016|tmm2|ambig|0|ambiguous option "e":
LOG BNC|BIGIP-NAME-016|tmm2|array|0|
LOG BNC|BIGIP-NAME-016|tmm2|info|0|0
LOG BNC|BIGIP-NAME-016|tmm2|ns|0|::
LOG BNC|BIGIP-NAME-016|tmm2|string|0|3
LOG BNC|BIGIP-NAME-016|tmm3|ambig|0|ambiguous option "e":
LOG BNC|BIGIP-NAME-016|tmm3|array|0|
LOG BNC|BIGIP-NAME-016|tmm3|info|0|0
LOG BNC|BIGIP-NAME-016|tmm3|ns|0|::
LOG BNC|BIGIP-NAME-016|tmm3|string|0|3
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
