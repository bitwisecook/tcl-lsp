# Object paths: nested folders, data groups, snatpools and tmsh property references

## Question

`experiments/name-handling/f5/questions/object-path-resolution.md` rows 5, 6 and 8: does a relative name from a nested folder search the parent folder; do data groups and snatpools resolve like pools; is an absolute path to another partition ever accepted; do tmsh property references (monitor, profile) use the same scope as iRule references?

Filed under [object-path-resolution](../bigip/questions/object-path-resolution.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. Partition `TenantA` with folder `/TenantA/sub`; pools `/TenantA/sub/w_here`, `/TenantA/w_parent`, `/TenantA/w_suffix` (member :19913, answering `backend`) and `/Common/w_parent`, `/Common/w_common` (member :19914, answering `backend:19914`); data groups `dg_here` in `/TenantA/sub` and `/Common`, `dg_parent` in `/TenantA`, `dg_common` in `/Common` (record `k` → which copy); snatpool `/Common/sp_common` with a TEST-NET member (`SETUP` lines). The rule lives in `/TenantA/sub` and is attached to `/TenantA/sub/bnc_vs` (default pool `/TenantA/sub/w_here`). An arm the loader refused was removed and the rule merged again; the script block is the final rule. The `APPLIANCE` lines then test tmsh property references (a pool monitor and a virtual-server profile) from the same folder. Everything was deleted and proved absent; the configuration was never saved.

The `/snat` request was reset: the snatpool's TEST-NET member is not routable from the lab, so its run-time effect was not reached; only its attach acceptance is a result.

## Script

```tcl-visible
ltm rule /TenantA/sub/bnc_rpath {
when HTTP_REQUEST {
  switch -- [HTTP::uri] {
    /here { pool w_here }
    /parent { pool w_parent }
    /common { pool w_common }
    /abs { pool /TenantA/w_parent }
    /dg { log local0. "BNCpa|dg|[class lookup k dg_here]|[class lookup k dg_parent]|[class lookup k dg_common]" }
    /dgabs { log local0. "BNCpa|dgabs|[class lookup k /Common/dg_here]" }
    /snat { snatpool sp_common }
  }
}
when HTTP_REQUEST_SEND { log local0. "BNCpa|send|[clientside {HTTP::uri}]|[LB::server pool]|[LB::server port]" }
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
LOAD rc=1 01070151:3: Rule [/TenantA/sub/bnc_rpath] error: Unable to find pool (/TenantB/w_suffix) referenced at line 6: [pool /TenantB/w_suffix]
Unexpected Error: Loading configuration process failed.
LOAD rc=0
LOAD rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/here
backend /here Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/parent
backend /parent Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/common
backend:19914 /common Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/abs
backend /abs Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/dg
backend /dg Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/dgabs
backend /dgabs Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
TRAFFIC rc=56 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/snat
 HTTP=000
curl: (56) Recv failure: Connection reset by peer
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/default
backend /default Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG tmm[3928] BNCpa|send|/here|/TenantA/sub/w_here|19913
LOG tmm3[3928] BNCpa|send|/parent|/TenantA/w_parent|19913
LOG tmm[3928] BNCpa|send|/common|/Common/w_common|19914
LOG tmm3[3928] BNCpa|send|/abs|/TenantA/w_parent|19913
LOG tmm3[3928] BNCpa|dg|sub|tenant|common-only
LOG tmm3[3928] BNCpa|send|/dg|/TenantA/sub/w_here|19913
LOG tmm[3928] BNCpa|dgabs|common
LOG tmm[3928] BNCpa|send|/dgabs|/TenantA/sub/w_here|19913
LOG tmm1[3928] BNCpa|send|/default|/TenantA/sub/w_here|19913
SETUP $ tmsh -q create auth partition TenantA
rc=0
SETUP $ tmsh -q create sys folder /TenantA/sub
rc=0
SETUP $ tmsh -q create ltm pool /TenantA/sub/w_here members add { 192.168.9.80:19913 }
rc=0
SETUP $ tmsh -q create ltm pool /TenantA/w_parent members add { 192.168.9.80:19913 }
rc=0
SETUP $ tmsh -q create ltm pool /Common/w_parent members add { 192.168.9.80:19914 }
rc=0
SETUP $ tmsh -q create ltm pool /Common/w_common members add { 192.168.9.80:19914 }
rc=0
SETUP $ tmsh -q create ltm pool /TenantA/w_suffix members add { 192.168.9.80:19913 }
rc=0
SETUP $ tmsh -q create ltm data-group internal /TenantA/sub/dg_here type string records add { k { data sub } }
rc=0
SETUP $ tmsh -q create ltm data-group internal /Common/dg_here type string records add { k { data common } }
rc=0
SETUP $ tmsh -q create ltm data-group internal /TenantA/dg_parent type string records add { k { data tenant } }
rc=0
SETUP $ tmsh -q create ltm data-group internal /Common/dg_common type string records add { k { data common-only } }
rc=0
SETUP $ tmsh -q create ltm snatpool /Common/sp_common members add { 192.0.2.40 }
rc=0
APPLIANCE $ tmsh -q create ltm monitor http /TenantA/bnc_mon send "GET /tenant"
rc=0
APPLIANCE $ tmsh -q create ltm monitor http /Common/bnc_mon send "GET /common"
rc=0
APPLIANCE $ tmsh -q create ltm pool /TenantA/sub/w_mon members add { 192.168.9.80:19913 } monitor bnc_mon
rc=0
APPLIANCE $ tmsh -q list ltm pool /TenantA/sub/w_mon monitor
ltm pool /TenantA/sub/w_mon {
    monitor /TenantA/bnc_mon
}
rc=0
APPLIANCE $ tmsh -q create ltm profile http /TenantA/bnc_http defaults-from /Common/http description tenant
rc=0
APPLIANCE $ tmsh -q create ltm profile http /Common/bnc_http defaults-from /Common/http description common
rc=0
APPLIANCE $ tmsh -q create ltm virtual /TenantA/sub/bnc_vs destination /TenantA/sub/192.168.9.24:19912 ip-protocol tcp profiles add { /Common/tcp bnc_http }
rc=0
APPLIANCE $ tmsh -q list ltm virtual /TenantA/sub/bnc_vs profiles
ltm virtual /TenantA/sub/bnc_vs {
    profiles {
        /TenantA/bnc_http {
            context all
        }
        tcp {
            context all
        }
    }
}
rc=0
APPLIANCE $ tmsh -q delete ltm virtual /TenantA/sub/bnc_vs
rc=0
APPLIANCE $ tmsh -q delete ltm profile http /TenantA/bnc_http
rc=0
APPLIANCE $ tmsh -q create ltm virtual /TenantA/sub/bnc_vs destination /TenantA/sub/192.168.9.24:19912 ip-protocol tcp profiles add { /Common/tcp bnc_http }
rc=0
APPLIANCE $ tmsh -q list ltm virtual /TenantA/sub/bnc_vs profiles
ltm virtual /TenantA/sub/bnc_vs {
    profiles {
        bnc_http {
            context all
        }
        tcp {
            context all
        }
    }
}
rc=0
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
