# F5-N13: `static::` across rules, procs and connections

## Question

`experiments/name-handling/f5/REQUEST.md` F5-N13 and corpus `corpus-f5-storage-context`: is a `static::` variable written in one rule's `RULE_INIT` visible to another rule's event and to a proc it calls; does a `static::` counter persist across connections per TMM; do plain locals persist?

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md), [f5-name-handling-request](../bigip/questions/f5-name-handling-request.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

Twelve requests, each on its own connection. A first version used `incr` on the unset counter and failed with `can't read "static::bnq13cnt": no such variable` (8.4 `incr` semantics); this run initialises it.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT { set static::bnq13 from-ra-init }
}
ltm rule /Common/bnc_rb {
proc rd {} { return [list [info exists static::bnq13] [expr {[info exists static::bnq13] ? $static::bnq13 : {}}] [info exists static::bnq13cnt]] }
when HTTP_REQUEST {
  log local0. "BNCn13|tmm[TMM::cmp_unit]|event=$static::bnq13|proc=[call rd]|cnt=[expr {[info exists static::bnq13cnt] ? $static::bnq13cnt : 0}]|local=[info exists bnq13local]"
  if {![info exists static::bnq13cnt]} { set static::bnq13cnt 0 }; incr static::bnq13cnt; set bnq13local 1; HTTP::respond 200 content ok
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
VIRTUAL rc=0
TRAFFIC rc=0 $ for i in $(seq 1 12); do curl -s -m3 -o /dev/null http://192.168.9.24:19912/c$i; done
LOG tmm[3928] BNCn13|tmm0|event=from-ra-init|proc=1 from-ra-init 0|cnt=0|local=0
LOG tmm2[3928] BNCn13|tmm2|event=from-ra-init|proc=1 from-ra-init 0|cnt=0|local=0
LOG tmm3[3928] BNCn13|tmm3|event=from-ra-init|proc=1 from-ra-init 0|cnt=0|local=0
LOG tmm1[3928] BNCn13|tmm1|event=from-ra-init|proc=1 from-ra-init 0|cnt=0|local=0
LOG tmm[3928] BNCn13|tmm0|event=from-ra-init|proc=1 from-ra-init 1|cnt=1|local=0
LOG tmm[3928] BNCn13|tmm0|event=from-ra-init|proc=1 from-ra-init 1|cnt=2|local=0
LOG tmm3[3928] BNCn13|tmm3|event=from-ra-init|proc=1 from-ra-init 1|cnt=1|local=0
LOG tmm[3928] BNCn13|tmm0|event=from-ra-init|proc=1 from-ra-init 1|cnt=3|local=0
LOG tmm1[3928] BNCn13|tmm1|event=from-ra-init|proc=1 from-ra-init 1|cnt=1|local=0
LOG tmm[3928] BNCn13|tmm0|event=from-ra-init|proc=1 from-ra-init 1|cnt=4|local=0
LOG tmm[3928] BNCn13|tmm0|event=from-ra-init|proc=1 from-ra-init 1|cnt=5|local=0
LOG tmm3[3928] BNCn13|tmm3|event=from-ra-init|proc=1 from-ra-init 1|cnt=2|local=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
