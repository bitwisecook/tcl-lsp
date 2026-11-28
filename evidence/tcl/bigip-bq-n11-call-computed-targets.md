# F5-N11: computed `call` targets and `rename` of a rule proc

## Question

`experiments/name-handling/f5/REQUEST.md` F5-N11 and corpus `corpus-f5-rule-path` / `corpus-f5-rule-lifetime`: how do bare, rule-qualified and partition-qualified `call` targets resolve across two rules, can a rule proc be renamed, and what fixes the binding when the provider rule is replaced, emptied or deleted?

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md), [f5-name-handling-request](../bigip/questions/f5-name-handling-request.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

Targets are held in a variable so the loader does not bind them; `rename` is called through a variable.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc p {} { return from-ra }
when HTTP_REQUEST { log local0. "BNCn11|ra-own|[call p]" }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST {
foreach t {p bnc_ra::p /Common/bnc_ra::p Common/bnc_ra::p ::bnc_ra::p bnc_rb::p} {
set c [catch {call $t} r]; log local0. "BNCn11|rb-computed|$t|$c|$r"
}
set rn rename; set c [catch {$rn p p2} r]; log local0. "BNCn11|rename-bare|$c|$r"
set c [catch {$rn bnc_ra::p p2} r]; log local0. "BNCn11|rename-qualified|$c|$r"
set c [catch {call bnc_ra::p} r]; log local0. "BNCn11|after-rename|$c|$r"
HTTP::respond 200 content ok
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
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/a
ok HTTP=200
LOG tmm[3928] BNCn11|ra-own|from-ra
LOG tmm[3928] BNCn11|rb-computed|p|1|proc p not found (line 1)     invoked from within "call $t"
LOG tmm[3928] BNCn11|rb-computed|bnc_ra::p|0|from-ra
LOG tmm[3928] BNCn11|rb-computed|/Common/bnc_ra::p|0|from-ra
LOG tmm[3928] BNCn11|rb-computed|Common/bnc_ra::p|1|proc p not found (line 1)     invoked from within "call $t"
LOG tmm[3928] BNCn11|rb-computed|::bnc_ra::p|1|proc ::bnc_ra::p - invalid namespace (line 1)     invoked from within "call $t"
LOG tmm[3928] BNCn11|rb-computed|bnc_rb::p|1|proc p not found (line 1)     invoked from within "call $t"
LOG tmm[3928] BNCn11|rename-bare|1|can't rename "p": command doesn't exist
LOG tmm[3928] BNCn11|rename-qualified|1|can't rename "bnc_ra::p": command doesn't exist
LOG tmm[3928] BNCn11|after-rename|0|from-ra
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
