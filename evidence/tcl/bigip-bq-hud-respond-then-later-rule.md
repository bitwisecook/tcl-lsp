# A later rule's handler after `HTTP::respond`

## Question

plan Q33 and bigip-name-checks item 38 (a): after one rule answers with `HTTP::respond`, does a later-priority handler in another rule run, what does `HTTP::has_responded` report there, and what does a second `HTTP::respond` do? The client outcome shows which response wins.

Filed under [hud-return-and-respond](../bigip/questions/hud-return-and-respond.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST priority 100 { HTTP::respond 200 content a; log local0. "BNC38|a" }
}
ltm rule /Common/bnc_rb {
when HTTP_REQUEST priority 300 { log local0. "BNC38|b|[HTTP::has_responded]"; set r [catch {HTTP::respond 200 content b} e]; log local0. "BNC38|b2|$r|$e" }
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
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
a HTTP=200
LOG tmm2[3744] BNC38|a
LOG tmm2[3744] BNC38|b|1
LOG tmm2[3744] BNC38|b2|1|Operation not supported. Multiple redirect/respond invocations not allowed (line 1)     invoked from within "HTTP::respond 200 content b"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
