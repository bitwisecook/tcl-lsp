# XC: an iRule proc calling `HTTP::path` on a virtual server without HTTP

## Question

`experiments/name-handling/f5/requests/xc-translation-source-owners-20261014.md`, Nested namespace and source availability: can an iRule procedure call the HTTP getters when invoked from `HTTP_REQUEST`, from `RULE_INIT`, and from `CLIENT_ACCEPTED`, and what namespace and level does it run in? Variant: the virtual server has only the `tcp` profile and the proc is called from `CLIENT_ACCEPTED`.

Filed under [command-missing-profile](../bigip/questions/command-missing-profile.md), [xc-translation-source-owners](../bigip/questions/xc-translation-source-owners.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc bnq_get {} { return [list [catch {HTTP::path} p] $p [catch {HTTP::host} h] $h] }
when CLIENT_ACCEPTED { log local0. "BNCxc|proc-nohttp|[call bnq_get]"; TCP::respond "done\n"; TCP::close }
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
VIRTUAL rc=1 01071912:3: HTTP::path in rule (/Common/bnc_ra) requires an associated HTTP or ICAP profile on the virtual-server (/Common/bnc_vs).
Unexpected Error: Loading configuration process failed.
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
