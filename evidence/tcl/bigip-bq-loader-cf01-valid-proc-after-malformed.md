# Rule loader: valid proc after malformed

## Question

bigip-name-checks section 6 item 18: the rule loader's treatment of top-level statements, procs named like keywords and file-level `priority`. `rule_loader_rejection` in `rust/tcl-compiler/src/command_binding/rule_declaration.rs` and its tests wait on these answers. Case: cf01-valid-proc-after-malformed

Filed under [rule-loader-top-level-statements](../bigip/questions/rule-loader-top-level-statements.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST
proc bad_proc
proc valid_proc {} { return ok }
when RULE_INIT { log local0. "BNC18|cf01|[call valid_proc]" }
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
LOAD rc=1 01070151:3: Rule [/Common/bnc_ra] error: /Common/bnc_ra:1: error: ["unexpected end of arguments;expected argument spec:WHEN_SCRIPT"][when HTTP_REQUEST]
/Common/bnc_ra:2: error: ["unexpected end of arguments;expected argument spec:ARGUMENT_N_DEFAULT"][proc bad_proc]

Unexpected Error: Loading configuration process failed.
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
