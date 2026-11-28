# Rule loader through REST: unknown then proc

## Question

bigip-name-checks section 6 item 18: the rule loader's treatment of top-level statements, procs named like keywords and file-level `priority`. `rule_loader_rejection` in `rust/tcl-compiler/src/command_binding/rule_declaration.rs` and its tests wait on these answers. Case: c-unknown-then-proc This copy was submitted as the `apiAnonymous` definition of an iControl REST `POST /mgmt/tm/ltm/rule`, so the text reaches mcpd's rule loader without the tmsh configuration parser.

Filed under [rule-loader-top-level-statements](../bigip/questions/rule-loader-top-level-statements.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. Everything was deleted afterwards and proved absent; the configuration was never saved.

The definition was created with `curl -u admin: -X POST http://localhost:8100/mgmt/tm/ltm/rule` on the appliance (local trust); `REST <status>` is the HTTP status, followed by the error message when not 200. The rule is not attached to a virtual server.

## Script

```tcl-visible
bnq18nosuch
proc bnq18q {} { return 1 }
when RULE_INIT { log local0. "BNC18|c|[call bnq18q]" }⟦EOF⟧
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
REST rc=400 "bnq18nosuch" unknown property
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
