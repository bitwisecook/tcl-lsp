# BIGIP-NAME-059: Inventory of namespaces and commands in TMM (TMM `RULE_INIT`)

## Question

Which child namespaces of `::` exist in the TMM interpreter, and how many commands and procs does it hold?

Cross-checks the registry's protocol namespace list (`ProtocolNamespaceSpec`, `rust/tcl-registry/src/profiles.rs`) against the interpreter, from the interpreter's side.

Filed under [bigip-name-059](../bigip/questions/bigip-name-059.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The rule is the check's `RULE_INIT` body exactly as printed in the work order, merged unattached as `ltm rule /Common/bnc_rNNN`; `RULE_INIT` runs on every TMM. Lines are collected from `/var/log/ltm` and de-duplicated.

## Script

```tcl-visible
ltm rule /Common/bnc_r59 {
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
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM `RULE_INIT`

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: rule load, `log local0.` lines in `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=0
LOG BNC|BIGIP-NAME-059|tmm0|ns0|0|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1
LOG BNC|BIGIP-NAME-059|tmm0|ns1|0|::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS
LOG BNC|BIGIP-NAME-059|tmm0|ns2|0|::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG
LOG BNC|BIGIP-NAME-059|tmm0|ns3|0|::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL
LOG BNC|BIGIP-NAME-059|tmm0|ns4|0|::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLICY ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS ::X509 ::XLAT ::XML ::gtm ::listen ::relate ::static
LOG BNC|BIGIP-NAME-059|tmm0|total|0|152 0 131
LOG BNC|BIGIP-NAME-059|tmm1|ns0|0|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1
LOG BNC|BIGIP-NAME-059|tmm1|ns1|0|::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS
LOG BNC|BIGIP-NAME-059|tmm1|ns2|0|::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG
LOG BNC|BIGIP-NAME-059|tmm1|ns3|0|::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL
LOG BNC|BIGIP-NAME-059|tmm1|ns4|0|::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLICY ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS ::X509 ::XLAT ::XML ::gtm ::listen ::relate ::static
LOG BNC|BIGIP-NAME-059|tmm1|total|0|152 0 131
LOG BNC|BIGIP-NAME-059|tmm2|ns0|0|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1
LOG BNC|BIGIP-NAME-059|tmm2|ns1|0|::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS
LOG BNC|BIGIP-NAME-059|tmm2|ns2|0|::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG
LOG BNC|BIGIP-NAME-059|tmm2|ns3|0|::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL
LOG BNC|BIGIP-NAME-059|tmm2|ns4|0|::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLICY ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS ::X509 ::XLAT ::XML ::gtm ::listen ::relate ::static
LOG BNC|BIGIP-NAME-059|tmm2|total|0|152 0 131
LOG BNC|BIGIP-NAME-059|tmm3|ns0|0|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1
LOG BNC|BIGIP-NAME-059|tmm3|ns1|0|::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS
LOG BNC|BIGIP-NAME-059|tmm3|ns2|0|::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG
LOG BNC|BIGIP-NAME-059|tmm3|ns3|0|::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL
LOG BNC|BIGIP-NAME-059|tmm3|ns4|0|::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLICY ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS ::X509 ::XLAT ::XML ::gtm ::listen ::relate ::static
LOG BNC|BIGIP-NAME-059|tmm3|total|0|152 0 131
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
