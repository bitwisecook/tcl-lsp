# Object paths: which pool a relative name selects at run time across partitions

## Question

`experiments/name-handling/f5/questions/object-path-resolution.md` rows 1–3 and 7, and bigip-name-checks item 26 (TS-08): when a rule names a pool by a relative name, which partition's pool does TMM select (the rule's, the virtual server's, `/Common`), what happens when only another partition has it, and does the attach check see it?

Filed under [object-path-resolution](../bigip/questions/object-path-resolution.md), [rule-partition-references](../bigip/questions/rule-partition-references.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. Partitions `TenantA` and `TenantB` and four pools were created first (`SETUP` lines): `/TenantA/web_c` → member :19913, `/Common/web_c` and `/Common/web_only_common` → :19914, `/TenantB/web_b` → :19914; the two backends answer `backend` and `backend:19914`. Each rule (one in `/TenantA`, one in `/Common`) was merged, then a virtual server `/TenantA/bnc_vs` (192.168.9.24:19912, `/Common/tcp` and `/Common/http`, default pool `/TenantA/web_c`, SNAT automap) attaching it. When the attach was refused for an arm (`Unable to find pool`), that arm was removed and the rule merged again; the script block holds each rule's final text. Everything was deleted and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /TenantA/bnc_rp {
when HTTP_REQUEST {
  switch -- [HTTP::uri] {
    /c { set c [catch {pool web_c} r] }
    /oc { set c [catch {pool web_only_common} r] }
    /cc { set c [catch {pool /Common/web_c} r] }
    default { set c - ; set r default }
  }
  log local0. "BNCop|/TenantA/bnc_rp|[HTTP::uri]|$c|$r"
}
when HTTP_REQUEST_SEND { log local0. "BNCop|/TenantA/bnc_rp|send|[clientside {HTTP::uri}]|[LB::server pool]|[LB::server addr]:[LB::server port]" }
}
ltm rule /Common/bnc_rp {
when HTTP_REQUEST {
  switch -- [HTTP::uri] {
    /c { set c [catch {pool web_c} r] }
    /oc { set c [catch {pool web_only_common} r] }
    /cc { set c [catch {pool /Common/web_c} r] }
    default { set c - ; set r default }
  }
  log local0. "BNCop|/Common/bnc_rp|[HTTP::uri]|$c|$r"
}
when HTTP_REQUEST_SEND { log local0. "BNCop|/Common/bnc_rp|send|[clientside {HTTP::uri}]|[LB::server pool]|[LB::server addr]:[LB::server port]" }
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
LOAD rc=1 01070151:3: Rule [/TenantA/bnc_rp] error: Unable to find pool (bnq_no_such_pool) referenced at line 7: [pool bnq_no_such_pool]
Unexpected Error: Loading configuration process failed.
LOAD rc=0
LOAD rc=1 01070151:3: Rule [/TenantA/bnc_rp] error: Unable to find pool (web_b) referenced at line 4: [pool web_b]
Unexpected Error: Loading configuration process failed.
LOAD rc=0
LOAD rc=0
LOAD rc=0
LOAD rc=1 01070151:3: Rule [/Common/bnc_rp] error: Unable to find pool (web_b) referenced at line 4: [pool web_b]
Unexpected Error: Loading configuration process failed.
LOAD rc=0
LOAD rc=1 01070151:3: Rule [/Common/bnc_rp] error: Unable to find pool (bnq_no_such_pool) referenced at line 6: [pool bnq_no_such_pool]
Unexpected Error: Loading configuration process failed.
LOAD rc=0
LOAD rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/c  [/TenantA/bnc_rp]
backend /c Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/oc  [/TenantA/bnc_rp]
backend:19914 /oc Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/cc  [/TenantA/bnc_rp]
backend:19914 /cc Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/d  [/TenantA/bnc_rp]
backend /d Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/c  [/Common/bnc_rp]
backend /c Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/oc  [/Common/bnc_rp]
backend:19914 /oc Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/cc  [/Common/bnc_rp]
backend:19914 /cc Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/d  [/Common/bnc_rp]
backend /d Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG tmm[3928] BNCop|/TenantA/bnc_rp|/c|0|
LOG tmm[3928] BNCop|/TenantA/bnc_rp|send|/c|/TenantA/web_c|192.168.9.80:19913
LOG tmm2[3928] BNCop|/TenantA/bnc_rp|/oc|0|
LOG tmm2[3928] BNCop|/TenantA/bnc_rp|send|/oc|/Common/web_only_common|192.168.9.80:19914
LOG tmm3[3928] BNCop|/TenantA/bnc_rp|/cc|0|
LOG tmm3[3928] BNCop|/TenantA/bnc_rp|send|/cc|/Common/web_c|192.168.9.80:19914
LOG tmm[3928] BNCop|/TenantA/bnc_rp|/d|-|default
LOG tmm[3928] BNCop|/TenantA/bnc_rp|send|/d|/TenantA/web_c|192.168.9.80:19913
LOG tmm[3928] BNCop|/Common/bnc_rp|/c|0|
LOG tmm[3928] BNCop|/Common/bnc_rp|send|/c|/TenantA/web_c|192.168.9.80:19913
LOG tmm3[3928] BNCop|/Common/bnc_rp|/oc|0|
LOG tmm3[3928] BNCop|/Common/bnc_rp|send|/oc|/Common/web_only_common|192.168.9.80:19914
LOG tmm2[3928] BNCop|/Common/bnc_rp|/cc|0|
LOG tmm2[3928] BNCop|/Common/bnc_rp|send|/cc|/Common/web_c|192.168.9.80:19914
LOG tmm3[3928] BNCop|/Common/bnc_rp|/d|-|default
LOG tmm3[3928] BNCop|/Common/bnc_rp|send|/d|/TenantA/web_c|192.168.9.80:19913
SETUP $ tmsh -q create auth partition TenantA
rc=0
SETUP $ tmsh -q create auth partition TenantB
rc=0
SETUP $ tmsh -q create ltm pool /TenantA/web_c members add { 192.168.9.80:19913 } monitor none
rc=0
SETUP $ tmsh -q create ltm pool /Common/web_c members add { 192.168.9.80:19914 } monitor none
rc=0
SETUP $ tmsh -q create ltm pool /Common/web_only_common members add { 192.168.9.80:19914 } monitor none
rc=0
SETUP $ tmsh -q create ltm pool /TenantB/web_b members add { 192.168.9.80:19914 } monitor none
rc=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
