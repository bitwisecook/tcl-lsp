# Shadowing sequence B7: restoring `HTTP::host` by renaming the saved native back

## Question

Shadowing of F5-provided commands (follow-up to the XC request's `proc HTTP::path` case): an iRule cannot declare `proc HTTP::path` at the top level, yet the same proc created at run time replaced the native getter. Which F5 and Tcl commands can a rule replace, unintentionally or not, through which spellings; does the replacement reach other rules and other TMMs; does deleting the rule undo it; and can it be undone without restarting TMM? Code that defines helper procs dynamically can silently change every other rule on the appliance, which the LSP should flag.

Filed under [owner-destructive-rename](../bigip/questions/owner-destructive-rename.md), [tmm-command-shadowing](../bigip/questions/tmm-command-shadowing.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. Each fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, exercised, deleted and proved absent, in the order shown (`=== merge n`). A merge with traffic was attached to `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http` profiles, SNAT automap; with pool `/Common/bnc_pool` for the first merge of a step, none for the check rule, which answers with `HTTP::respond`). The configuration was never saved.

This is step 14 of one ordered sequence that began with `bigstart restart tmm` and ended with another (`shadow-00` .. `shadow-99`). A run-time replacement persists in every TMM interpreter after its rule is deleted, so each step sees the steps before it. `RULE_INIT` deletes the wrapper proc and renames `::bnq_native_host` back to `::HTTP::host`; then `::HTTP::uri`, `::lsearch` and `::IP::client_addr` procs are deleted with `rename … {}`. The check rule logs `HTTP::uri`, `HTTP::host`, `b64encode x`, `lsearch {a b} b`, `IP::client_addr` and the procs in namespaces, for 16 requests spread over the TMMs.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when RULE_INIT { set d {rename ::HTTP::host {}; rename ::bnq_native_host ::HTTP::host}; set c [catch {uplevel #0 $d} r]; set d2 {foreach p {::HTTP::uri ::lsearch ::IP::client_addr} { catch {rename $p {}} }}; set c2 [catch {uplevel #0 $d2} r2]; log local0. "BNCsh|B7|tmm[TMM::cmp_unit]|$c|$r|$c2|$r2" }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST {
  set out {}
  foreach {l s} {uri {HTTP::uri} host {HTTP::host} b64 {b64encode x} lsearch {lsearch {a b} b} cip {IP::client_addr} procs {info procs ::*::*} gprocs {info procs ::bnq*}} {
    lappend out "$l=[catch {eval $s} r]:$r"
  }
  log local0. "BNCsh|shadow-b7-restore-by-rename|tmm[TMM::cmp_unit]|[join $out |]"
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
=== merge 1: /Common/bnc_ra
LOAD rc=0
LOG tmm1[32274] BNCsh|B7|tmm1|0||0|
LOG tmm3[32274] BNCsh|B7|tmm3|0||0|
LOG tmm[32274] BNCsh|B7|tmm0|0||0|
LOG tmm2[32274] BNCsh|B7|tmm2|0||0|
=== merge 2: /Common/bnc_rb
LOAD rc=0
VIRTUAL rc=0
TRAFFIC rc=0 $ for i in $(seq 1 16); do curl -s -m3 -o /dev/null -H 'Host: host.example' http://192.168.9.24:19912/u$i; done
LOG tmm[32274] BNCsh|shadow-b7-restore-by-rename|tmm0|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm1[32274] BNCsh|shadow-b7-restore-by-rename|tmm1|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm2[32274] BNCsh|shadow-b7-restore-by-rename|tmm2|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm[32274] BNCsh|shadow-b7-restore-by-rename|tmm0|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm[32274] BNCsh|shadow-b7-restore-by-rename|tmm0|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm2[32274] BNCsh|shadow-b7-restore-by-rename|tmm2|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm1[32274] BNCsh|shadow-b7-restore-by-rename|tmm1|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm2[32274] BNCsh|shadow-b7-restore-by-rename|tmm2|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm[32274] BNCsh|shadow-b7-restore-by-rename|tmm0|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm1[32274] BNCsh|shadow-b7-restore-by-rename|tmm1|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm[32274] BNCsh|shadow-b7-restore-by-rename|tmm0|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm[32274] BNCsh|shadow-b7-restore-by-rename|tmm0|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm2[32274] BNCsh|shadow-b7-restore-by-rename|tmm2|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm2[32274] BNCsh|shadow-b7-restore-by-rename|tmm2|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm2[32274] BNCsh|shadow-b7-restore-by-rename|tmm2|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
LOG tmm2[32274] BNCsh|shadow-b7-restore-by-rename|tmm2|uri=1:invalid command name "HTTP::uri"|host=0:host.example|b64=1:invalid command name "b64encode"|lsearch=1:invalid command name "lsearch"|cip=1:invalid command name "IP::client_addr"|procs=0:|gprocs=0:
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
