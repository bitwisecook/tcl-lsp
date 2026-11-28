# Corpus: `call` of the same proc tail in two partitions

## Question

`corpus-f5-rule-path` (cross-partition variant): with `proc p` in rules named `bnc_prov` in both `/Common` and `/TenantA`, what does `call` select through `p`, `bnc_prov::p`, `/Common/bnc_prov::p`, `/TenantA/bnc_prov::p` and `TenantA/bnc_prov::p`, and does the caller rule's own partition or the virtual server's partition decide the relative form?

Filed under [corpus-f5-rule-procedures](../bigip/questions/corpus-f5-rule-procedures.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. Partition `TenantA` was created; rules `/Common/bnc_prov` and `/TenantA/bnc_prov` each define `proc p` returning their partition; the caller rule was attached to virtual server `/TenantA/bnc_vs` (192.168.9.24:19912, `/Common/tcp` and `/Common/http`, no pool; the caller answers with `HTTP::respond`). Two runs: the caller in `/TenantA` (first fragment set), then the caller in `/Common` attached to the same `/TenantA` virtual server (second set). Each target is held in a variable (computed) except the final literal `call bnc_prov::p`. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_prov {
proc p {} { return common-prov }
}
ltm rule /TenantA/bnc_prov {
proc p {} { return tenant-prov }
}
ltm rule /TenantA/bnc_caller {
when HTTP_REQUEST {
  foreach t {p bnc_prov::p /Common/bnc_prov::p /TenantA/bnc_prov::p TenantA/bnc_prov::p} {
    set c [catch {call $t} r]; log local0. "BNCxp|computed|$t|$c|$r"
  }
  log local0. "BNCxp|literal-rel|[call bnc_prov::p]"
  HTTP::respond 200 content ok
}
}
ltm rule /Common/bnc_prov {
proc p {} { return common-prov }
}
ltm rule /TenantA/bnc_prov {
proc p {} { return tenant-prov }
}
ltm rule /Common/bnc_caller {
when HTTP_REQUEST {
  foreach t {bnc_prov::p /Common/bnc_prov::p /TenantA/bnc_prov::p} {
    set c [catch {call $t} r]; log local0. "BNCxq|computed|$t|$c|$r"
  }
  log local0. "BNCxq|literal-rel|[call bnc_prov::p]"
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
LOAD rc=0
VIRTUAL rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
ok HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
ok HTTP=200
LOG tmm1[4293] BNCxp|computed|p|1|proc p not found (line 1)     invoked from within "call $t"
LOG tmm1[4293] BNCxp|computed|bnc_prov::p|0|tenant-prov
LOG tmm1[4293] BNCxp|computed|/Common/bnc_prov::p|0|common-prov
LOG tmm1[4293] BNCxp|computed|/TenantA/bnc_prov::p|0|tenant-prov
LOG tmm1[4293] BNCxp|computed|TenantA/bnc_prov::p|1|proc p not found (line 1)     invoked from within "call $t"
LOG tmm1[4293] BNCxp|literal-rel|tenant-prov
LOG tmm3[4293] BNCxq|computed|bnc_prov::p|0|tenant-prov
LOG tmm3[4293] BNCxq|computed|/Common/bnc_prov::p|0|common-prov
LOG tmm3[4293] BNCxq|computed|/TenantA/bnc_prov::p|0|tenant-prov
LOG tmm3[4293] BNCxq|literal-rel|tenant-prov
SETUP $ tmsh create auth partition TenantA
rc=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
