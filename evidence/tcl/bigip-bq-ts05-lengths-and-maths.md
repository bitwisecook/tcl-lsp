# TS-05: string lengths and maths per TMM

## Question

bigip-name-checks section 6 item 23 (TS-05), tests `measured_counted_lengths_keep_dynamic_bytes_and_literal_strings_separate_from_host` and `authored_functions_keep_independent_worker_random_and_precision_contexts`: `string length` of a 4-byte literal and of built byte strings, `abs(077)`, `sqrt(2)`, on every TMM.

Filed under [ts05-lengths-and-maths](../bigip/questions/ts05-lengths-and-maths.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

Run in `RULE_INIT` on all TMMs; the rule is not attached. The 2- and 3-byte literals the check mentions cannot appear in rule source on this release (they are refused at load), so the byte strings are built with `binary format`. A first version with a literal `expr {sqrt(2)}` was refused at load (`unknown math function "sqrt"`); here `sqrt` is evaluated from a variable at run time.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
set b1 [binary format H* f09f9880]
set b2 [binary format H* c3a9]
log local0. "BNCts05|tmm[TMM::cmp_unit]|[string length "😀"]|[string length $b1]|[string length $b2]|[string length $b1$b2]|[expr {abs(077)}]"
set s {expr {sqrt(2)}}
set c [catch {eval $s} r]
log local0. "BNCts05|tmm[TMM::cmp_unit]|sqrt-runtime|$c|$r"
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh load sys config merge file`, client traffic, `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG tmm1[3744] BNCts05|tmm1|4|4|2|6|63
LOG tmm1[3744] BNCts05|tmm1|sqrt-runtime|1|unknown math function "sqrt"
LOG tmm3[3744] BNCts05|tmm3|4|4|2|6|63
LOG tmm3[3744] BNCts05|tmm3|sqrt-runtime|1|unknown math function "sqrt"
LOG tmm2[3744] BNCts05|tmm2|4|4|2|6|63
LOG tmm2[3744] BNCts05|tmm2|sqrt-runtime|1|unknown math function "sqrt"
LOG tmm[3744] BNCts05|tmm0|4|4|2|6|63
LOG tmm[3744] BNCts05|tmm0|sqrt-runtime|1|unknown math function "sqrt"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
