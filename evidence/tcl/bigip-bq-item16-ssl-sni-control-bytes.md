# Item 16: `SSL::sni name` for a server name with control bytes

## Question

bigip-name-checks section 6 item 16: the registry colours `SSL::sni` (in `CLIENTSSL_CLIENTHELLO`) as `FQDN`, a DNS name with no whitespace or control characters. Does TMM pass a server_name of `a b\r\nc` (and one with a NUL) through?

Filed under [taint-getter-colours](../bigip/questions/taint-getter-colours.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} clientssl { context clientside } }`, SNAT automap, no pool then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The client is `proto_peers.py tls-hello` on the traffic host: one hand-built TLS 1.2 ClientHello per connection whose server_name extension carries the bytes given in hexadecimal (`a b\r\nc`, `www.example.com`, `a\0b`); it does not complete the handshake. The virtual server has `tcp` and the built-in `clientssl` profile and no pool.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when CLIENTSSL_CLIENTHELLO {
  set c [catch {SSL::sni name} n]; binary scan $n H* h
  set c2 [catch {SSL::extensions -type 0} x]; binary scan $x H* hx
  log local0. "BNCsni|$c|$h|$c2|$hx"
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
TRAFFIC rc=0 $ python3 /var/tmp/bnc_proto_peers.py tls-hello 192.168.9.24 19912 6120620d0a63
REPLY 160303005202 64
SENT server_name 6120620d0a63
TRAFFIC rc=0 $ python3 /var/tmp/bnc_proto_peers.py tls-hello 192.168.9.24 19912 7777772e6578616d706c652e636f6d
REPLY 160303005202 64
SENT server_name 7777772e6578616d706c652e636f6d
TRAFFIC rc=0 $ python3 /var/tmp/bnc_proto_peers.py tls-hello 192.168.9.24 19912 610062
REPLY 160303005202 64
SENT server_name 610062
LOG tmm1[4293] BNCsni|0||0|0000000b00090000066120620d0a63
LOG tmm[4293] BNCsni|0||0|00000014001200000f7777772e6578616d706c652e636f6d
LOG tmm[4293] BNCsni|0||0|000000080006000003610062
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
