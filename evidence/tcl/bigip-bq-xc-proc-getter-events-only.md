# XC: an iRule proc calling the HTTP getters from `CLIENT_ACCEPTED` and `HTTP_REQUEST`

## Question

`experiments/name-handling/f5/requests/xc-translation-source-owners-20261014.md`, Nested namespace and source availability: can an iRule procedure call the HTTP getters when invoked from `HTTP_REQUEST`, from `RULE_INIT`, and from `CLIENT_ACCEPTED`, and what namespace and level does it run in? Variant: without the `RULE_INIT` caller, whose presence made the attach fail with a cmd/event/profile requirement.

Filed under [xc-translation-source-owners](../bigip/questions/xc-translation-source-owners.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc bnq_get {} { set ns namespace; return [list [$ns current] [info level] [catch {HTTP::path} p] $p [catch {HTTP::method} m] $m] }
when CLIENT_ACCEPTED { log local0. "BNCxc|proc-ca|[call bnq_get]" }
when HTTP_REQUEST { log local0. "BNCxc|proc-req|[call bnq_get]"; HTTP::respond 200 content ok }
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
VIRTUAL rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/probe/Path
ok HTTP=200
LOG tmm1[20646] BNCxc|proc-ca|:: 3 1 {} 1 {}
LOG tmm1[20646] BNCxc|proc-req|:: 3 0 /probe/Path 0 GET
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
