# TS-10: `HTTP::payload` round trip of non-UTF-8 bytes

## Question

bigip-name-checks section 6 item 28 (TS-10): does `set p [HTTP::payload]; HTTP::payload replace 0 [string length $p] $p` change the bytes the server receives for a body of `\xff\xfe` and non-ASCII UTF-8? S110 warns that the round trip is lossy.

Filed under [ts10-payload-roundtrip](../bigip/questions/ts10-payload-roundtrip.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The body is the bytes `61 ff fe c3 a9 7a`. The backend echoes the body it received decoded as Latin-1 (`backend /p body=...`); `od -c` shows the echoed bytes.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST { HTTP::collect [HTTP::header Content-Length] }
when HTTP_REQUEST_DATA { set p [HTTP::payload]; binary scan $p H* h; log local0. "BNCts10|[string length $p]|$h"; HTTP::payload replace 0 [string length $p] $p; binary scan [HTTP::payload] H* h2; log local0. "BNCts10|after|$h2"; HTTP::release }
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
TRAFFIC rc=0 $ printf 'a\xff\xfe\xc3\xa9z' > /tmp/bnc_ts10.bin; curl -sS -m5 --data-binary @/tmp/bnc_ts10.bin http://192.168.9.24:19912/p | od -An -c
   b   a   c   k   e   n   d       /   p       b   o   d   y   =
   a 303 277 303 276 303 203 302 251   z  \n
LOG tmm[3744] BNCts10|6|61fffec3a97a
LOG tmm[3744] BNCts10|after|61fffec3a97a
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
