# F5-N11: replacing, emptying and deleting the provider rule

## Question

`experiments/name-handling/f5/REQUEST.md` F5-N11 and corpus `corpus-f5-rule-path` / `corpus-f5-rule-lifetime`: how do bare, rule-qualified and partition-qualified `call` targets resolve across two rules, can a rule proc be renamed, and what fixes the binding when the provider rule is replaced, emptied or deleted?

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md), [f5-name-handling-request](../bigip/questions/f5-name-handling-request.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

Merges in order: both rules; virtual server with `bnc_rb` only; request 1; `bnc_ra` replaced (v2); request 2; `bnc_ra` replaced by a rule without `p` (refused); request 3; `tmsh delete ltm rule /Common/bnc_ra` (refused); request 4. All four fragments are in the script block in merge order.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc p {} { return v1 }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST { log local0. "BNCn11|replaced|[call bnc_ra::p]"; HTTP::respond 200 content ok }
}
ltm rule /Common/bnc_ra {
proc p {} { return v2 }
}
ltm rule /Common/bnc_ra {
when RULE_INIT { }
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
LOAD rc=0
LOAD rc=1 010716ac:3: /Common/bnc_ra::p(rule::procedure) cannot be found.
Unexpected Error: Loading configuration process failed.
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/1
ok HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/2
ok HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/3
ok HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/4
ok HTTP=200
LOG tmm3[3928] BNCn11|replaced|v1
LOG tmm2[3928] BNCn11|replaced|v2
LOG tmm3[3928] BNCn11|replaced|v2
LOG tmm3[3928] BNCn11|replaced|v2
APPLIANCE $ tmsh delete ltm rule /Common/bnc_ra (while bnc_rb calls it)
01070265:3: The rule (/Common/bnc_ra) cannot be deleted because it is in use by a rule (/Common/bnc_rb).
rc=1
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
