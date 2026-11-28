# Item 16: `SSL::sni name` in each client-SSL event of a completed handshake

## Question

bigip-name-checks section 6 item 16 follow-up: `SSL::sni name` returned empty in `CLIENTSSL_CLIENTHELLO`. Is it populated in `CLIENTSSL_HANDSHAKE` or `HTTP_REQUEST` once a handshake completes with a server name?

Filed under [taint-getter-colours](../bigip/questions/taint-getter-colours.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} clientssl { context clientside } http {} }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when CLIENTSSL_CLIENTHELLO { log local0. "BNCsn|hello|[SSL::sni name]|[SSL::extensions exists -type 0]" }
when CLIENTSSL_HANDSHAKE { log local0. "BNCsn|handshake|[SSL::sni name]" }
when HTTP_REQUEST { log local0. "BNCsn|request|[SSL::sni name]|[HTTP::host]"; HTTP::respond 200 content ok }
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
TRAFFIC rc=0 $ curl -sk -m5 --resolve sni.example:19912:192.168.9.24 https://sni.example:19912/x -w ' HTTP=%{http_code}\n'
ok HTTP=200
LOG tmm[4293] BNCsn|hello||1
LOG tmm[4293] BNCsn|handshake|
LOG tmm[4293] BNCsn|request||sni.example:19912
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
