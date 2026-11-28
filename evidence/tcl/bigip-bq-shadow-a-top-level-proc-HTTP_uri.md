# Shadowing sequence A: a top-level rule proc named `HTTP_uri`

## Question

Shadowing of F5-provided commands (follow-up to the XC request's `proc HTTP::path` case): an iRule cannot declare `proc HTTP::path` at the top level, yet the same proc created at run time replaced the native getter. Which F5 and Tcl commands can a rule replace, unintentionally or not, through which spellings; does the replacement reach other rules and other TMMs; does deleting the rule undo it; and can it be undone without restarting TMM? Code that defines helper procs dynamically can silently change every other rule on the appliance, which the LSP should flag.

Filed under [tmm-command-shadowing](../bigip/questions/tmm-command-shadowing.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. Each fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, exercised, deleted and proved absent, in the order shown (`=== merge n`). A merge with traffic was attached to `/Common/bnc_vs` on 192.168.9.24:19912 (`tcp` and `http` profiles, SNAT automap; with pool `/Common/bnc_pool` for the first merge of a step, none for the check rule, which answers with `HTTP::respond`). The configuration was never saved.

This is step 6 of one ordered sequence that began with `bigstart restart tmm` and ended with another (`shadow-00` .. `shadow-99`). A run-time replacement persists in every TMM interpreter after its rule is deleted, so each step sees the steps before it. An unqualified top-level `proc HTTP_uri` beside a handler that uses the native command and then `call HTTP_uri`. The check rule logs `HTTP::uri`, `HTTP::host`, `b64encode x`, `lsearch {a b} b`, `IP::client_addr` and the procs in namespaces, for 16 requests spread over the TMMs.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
proc HTTP_uri {args} { return proc-HTTP_uri }
when HTTP_REQUEST { log local0. "BNCsh|A|HTTP_uri|native=[HTTP::uri]"; log local0. "BNCsh|A|HTTP_uri|call=[call HTTP_uri]|info=[info commands HTTP_uri]"; HTTP::respond 200 content ok }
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
VIRTUAL rc=0
TRAFFIC rc=56 $ curl -s -m3 -o /dev/null -H 'Host: host.example' http://192.168.9.24:19912/one
LOG tmm2[32274] BNCsh|A|HTTP_uri|native=/one
TCLERR TCL error: /Common/bnc_ra <HTTP_REQUEST> - wrong # args: should be "call HTTP_uri <args>     while executing "call HTTP_uri"
RST RST sent from 192.168.9.24:19912 to 192.168.9.80:41424, [0x319692f:1871] iRule execution error
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
