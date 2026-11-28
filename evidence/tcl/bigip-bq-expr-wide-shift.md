# `expr {1 << 70}` in TMM

## Question

bigip-name-checks section 6 item 10: the constant folder folds `1 << 70` to 0 under `f5-irules`, as tclsh 8.4.20 does. Anything other than `0 1 0` means the F5 profile needs its own arithmetic model (`tcl_expr_eval::tests::the_old_folder_stays_within_the_targets_tower`).

Filed under [expr-wide-shift](../bigip/questions/expr-wide-shift.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT { log local0. "BNC10|[expr {1 << 70}] [expr {(1 << 70) == 0}] [expr {-(1 << 70)}]" }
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
LOG tmm[3744] BNC10|64 0 -64
LOG tmm2[3744] BNC10|64 0 -64
LOG tmm1[3744] BNC10|64 0 -64
LOG tmm3[3744] BNC10|64 0 -64
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
