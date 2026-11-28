# BIGIP-NAME-059: Which child namespaces of `::` exist in the TMM interpreter, and how many commands and procs does it hold?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-059
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Cross-checks the registry's protocol namespace list (`ProtocolNamespaceSpec`, `rust/tcl-registry/src/profiles.rs`) against the interpreter, from the interpreter's side.

## What is needed

Which child namespaces of `::` exist in the TMM interpreter, and how many commands and procs does it hold?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `ns0` (F5 `0\|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1`, control `0\|::tcl`), `ns1` (F5 `0\|::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS`, control `0\|`), `ns2` (F5 `0\|::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG`, control `0\|`), `ns3` (F5 `0\|::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL`, control `0\|`), `ns4` (F5 `0\|::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLICY ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS  | [check-059-tmm](../../tcl/bigip-bq-check-059-tmm.md) · [check-059-tclsh84](../../tcl/bigip-bq-check-059-tclsh84.md) |

All evidence files for this question:

- [check-059-tclsh84](../../tcl/bigip-bq-check-059-tclsh84.md)
- [check-059-tmm](../../tcl/bigip-bq-check-059-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-059:

````markdown
#### BIGIP-NAME-059 — Inventory of namespaces and commands in TMM

- **Question.** Which child namespaces of `::` exist in the TMM interpreter, and how many commands and procs does it hold?
- **Why the toolchain needs it.** Cross-checks the registry's protocol namespace list (`ProtocolNamespaceSpec`, `rust/tcl-registry/src/profiles.rs`) against the interpreter, from the interpreter's side.
- **Environments.** TMM `RULE_INIT`.
- **Already on record.** 21.1.0.1: 152 commands from `info commands` in TMM (`BigIpExecutionContext::TmmIRule` documentation). The namespace list has not been enumerated (`docs/design/f5/bigip-irule-parser-measurements.md` §12).
- **Note.** If `ns4` is long enough to be cut by syslog, split it further.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-059
    set bnc_obs {
        total {list [llength [info commands]] [llength [info procs]] [llength [namespace children ::]]}
        ns0   {lrange [lsort [namespace children ::]] 0 11}
        ns1   {lrange [lsort [namespace children ::]] 12 23}
        ns2   {lrange [lsort [namespace children ::]] 24 35}
        ns3   {lrange [lsort [namespace children ::]] 36 47}
        ns4   {lrange [lsort [namespace children ::]] 48 end}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `total` | `0`, to be recorded | n/a | n/a |
| `ns0` | `0`, to be recorded (stock tclsh 8.4 has only `::tcl`) | n/a | n/a |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: ns0, ns1, ns2, ns3, ns4, total. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. The TMM namespace inventory is the answer; the control has only `::tcl`.

## Still open

Nothing for 21.x.
