# `lassign` in TMM

## Question

bigip-name-checks section 6 item 32: does TMM have `lassign`, with the Tcl 8.5 grammar? `tcl-irule-test`'s `harness_runs_the_tmm_84_surface` uses it and the Rust VM refuses it under `f5-irules`.

Filed under [lassign-in-tmm](../bigip/questions/lassign-in-tmm.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached; each script is held in a variable and run with `eval` under `catch`, so the rule loader does not see a literal `lassign`. A separate literal case records load acceptance.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT {
set s {list [lassign {a b c} x y] $x $y}
set c [catch {eval $s} r]
log local0. "BNC32|assign|$c|$r"
set s {lassign {a b}}
set c [catch {eval $s} r]
log local0. "BNC32|no-vars|$c|$r"
set s {list [lassign {a b c} x y z w] $w}
set c [catch {eval $s} r]
log local0. "BNC32|extra-vars|$c|$r"
set s {info commands lassign}
set c [catch {eval $s} r]
log local0. "BNC32|info|$c|$r"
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
LOG tmm3[3744] BNC32|assign|1|invalid command name "lassign"
LOG tmm3[3744] BNC32|no-vars|1|invalid command name "lassign"
LOG tmm3[3744] BNC32|extra-vars|1|invalid command name "lassign"
LOG tmm3[3744] BNC32|info|0|
LOG tmm1[3744] BNC32|assign|1|invalid command name "lassign"
LOG tmm1[3744] BNC32|no-vars|1|invalid command name "lassign"
LOG tmm2[3744] BNC32|assign|1|invalid command name "lassign"
LOG tmm2[3744] BNC32|no-vars|1|invalid command name "lassign"
LOG tmm2[3744] BNC32|extra-vars|1|invalid command name "lassign"
LOG tmm2[3744] BNC32|info|0|
LOG tmm[3744] BNC32|assign|1|invalid command name "lassign"
LOG tmm[3744] BNC32|no-vars|1|invalid command name "lassign"
LOG tmm[3744] BNC32|extra-vars|1|invalid command name "lassign"
LOG tmm[3744] BNC32|info|0|
LOG tmm1[3744] BNC32|extra-vars|1|invalid command name "lassign"
LOG tmm1[3744] BNC32|info|0|
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
