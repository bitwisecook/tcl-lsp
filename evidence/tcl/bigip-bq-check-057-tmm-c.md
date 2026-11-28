# BIGIP-NAME-057: Load-time resolution of literal command names (rule 3)

## Question

Does the rule loader reject a literal unknown command, a literal `namespace`, and a direct call of a top-level proc, while accepting the same name when it is computed?

`Family::closed_load_time_resolution` and `Family::declaration_only_top_level` (`rust/tcl-dialect/src/model/family.rs`) are true only for `F5Irules`; they turn unknown-command findings into errors for iRules.

Filed under [bigip-name-057](../bigip/questions/bigip-name-057.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below (the check's rule text as printed, wrapped in `ltm rule` where it was a bare `when` block) was merged after its names were proved absent; Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_r57c {
proc bnq57p {} { return 1 }
when RULE_INIT { set bnq57x [bnq57p] }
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
LOAD rc=1 01070151:3: Rule [/Common/bnc_r57c] error: /Common/bnc_r57c:2: error: [undefined procedure: bnq57p][bnq57p]

Unexpected Error: Loading configuration process failed.
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
