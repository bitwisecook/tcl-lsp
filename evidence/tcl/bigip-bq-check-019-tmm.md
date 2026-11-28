# BIGIP-NAME-019: `namespace qualifiers` and `namespace tail` on odd spellings (TMM `RULE_INIT`)

## Question

How do the two string operations treat colon runs, trailing colons and single colons?

Selects `NativeNameProtocol::namespace_qualifier_bytes`, `namespace_tail_bytes` and `namespace_text_result` (`rust/tcl-syntax/src/naming/native.rs`); the last has an 8.4-specific result form.

Filed under [bigip-name-019](../bigip/questions/bigip-name-019.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r19 {
when RULE_INIT {
    set bnc_id BIGIP-NAME-019
    set bnc_obs {
        quals {list [namespace qualifiers ::a::b::c] [namespace qualifiers a:::b] [namespace qualifiers :::::] [namespace qualifiers foo:::] [namespace qualifiers a:b] [namespace qualifiers ::a]}
        tails {list [namespace tail ::a::b::c] [namespace tail a:::b] [namespace tail :::::] [namespace tail foo:::] [namespace tail a:b] [namespace tail ::]}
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
LOG BNC|BIGIP-NAME-019|tmm0|quals|0|::a::b a {} foo {} {}
LOG BNC|BIGIP-NAME-019|tmm0|tails|0|c b {} {} a:b {}
LOG BNC|BIGIP-NAME-019|tmm1|quals|0|::a::b a {} foo {} {}
LOG BNC|BIGIP-NAME-019|tmm1|tails|0|c b {} {} a:b {}
LOG BNC|BIGIP-NAME-019|tmm2|quals|0|::a::b a {} foo {} {}
LOG BNC|BIGIP-NAME-019|tmm2|tails|0|c b {} {} a:b {}
LOG BNC|BIGIP-NAME-019|tmm3|quals|0|::a::b a {} foo {} {}
LOG BNC|BIGIP-NAME-019|tmm3|tails|0|c b {} {} a:b {}
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
