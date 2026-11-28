# Interpreter identity: TMM `RULE_INIT`

## Question

plan Q11: is the interpreter that runs tmsh `cli script` objects the `scriptd` build of f5-tcl (the iApp and iCall interpreter), or a third build? Item 301 models it. Known differences on record are in `tcl_platform` and `info vartype`. Each context runs the same probe body: patch level, `tcl_platform`, whether `info vartype` exists, the command count and list, the current namespace and level, `info library`, `info loaded` and the executable.

Filed under [owner-84-baseline](../bigip/questions/owner-84-baseline.md), [scriptd-interpreter-identity](../bigip/questions/scriptd-interpreter-identity.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned, in the TMM `RULE_INIT` context. The fragment below was merged with `tmsh load sys config merge file` after its object names were proved absent, executed, deleted and proved absent; the configuration was never saved.

The probe body is identical in every context of this set; only the wrapper and the emitter differ. Each labelled script runs under `catch` with `eval`.

## Script

```tcl-visible
ltm rule /Common/bnc_rq {
when RULE_INIT {
set bq_obs {
    patchlevel {info patchlevel}
    tclversion {info tclversion}
    tcl_patchLevel {list [info exists ::tcl_patchLevel] [expr {[info exists ::tcl_patchLevel] ? $::tcl_patchLevel : {}}]}
    platform {array get ::tcl_platform}
    vartype {info vartype ::tcl_platform}
    vartype-scalar {set ::bq_v 1; set r [info vartype ::bq_v]; unset ::bq_v; set r}
    ncommands {llength [info commands]}
    commands {lsort [info commands]}
    namespace {list [namespace current] [info level]}
    children {lsort [namespace children ::]}
    library {info library}
    loaded {info loaded}
    executable {info nameofexecutable}
    encoding {encoding system}
    hostname {info hostname}
    pid {string is integer [pid]}
}
foreach {bq_l bq_s} $bq_obs {
    set bq_c [catch {eval $bq_s} bq_r]
    if {[string length $bq_r] <= 700} { log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l| $bq_c|$bq_r"; continue }
    for {set bq_i 0} {$bq_i * 700 < [string length $bq_r]} {incr bq_i} {
        log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l#$bq_i|$bq_c|[string range $bq_r [expr {$bq_i * 700}] [expr {$bq_i * 700 + 699}]]"
    }
}
log local0. "BQ|tmm[TMM::cmp_unit]|done|1"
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
LOG BQ|tmm0|children#0|0|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1 ::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS ::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG ::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL ::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLIC
LOG BQ|tmm0|children#1|0|Y ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS ::X509 ::XLAT ::XML ::gtm ::listen ::relate ::static
LOG BQ|tmm0|commands#0|0|active_members active_nodes after append array b64decode b64encode binary break call case catch class client_addr client_port clientside clock clone close concat connect continue cpu crc32 decode_uri discard domain drop eof error eval event expr fasthash fblocked fcopy fileevent findclass findstr flush for foreach format forward getfield gets global htonl htons http_close http_cookie http_header http_host http_method http_uri http_version if ifile incr info interp ip_addr ip_protocol ip_tos ip_ttl join lappend lasthop lindex link_qos linsert list listen llength llookup log lrange lreplace lsearch lset lsort matchclass mcget md5 members namespace nexthop node nodes ntohl ntohs package peer pe
LOG BQ|tmm0|commands#1|0|m_dtos persist pid pool proc puts rateclass read recv redirect regexp regsub reject relate_client relate_server rename return rmd160 scan scope_exists seek send server_addr server_port serverside session set sha1 sha256 sha384 sha512 sharedvar snat snatpool split string subst substr switch table tcpdump tell time trace traffic_group translate unset update uplevel upvar urlcatblindquery urlcatquery use variable virtual vlan_id vwait whereis while
LOG BQ|tmm0|done|1
LOG BQ|tmm0|encoding| 1|invalid command name "encoding"
LOG BQ|tmm0|executable| 0|
LOG BQ|tmm0|hostname| 0|bigip.bitwisecook.org
LOG BQ|tmm0|library| 1|no library has been specified for Tcl
LOG BQ|tmm0|loaded| 0|
LOG BQ|tmm0|namespace| 0|:: 0
LOG BQ|tmm0|ncommands| 0|152
LOG BQ|tmm0|patchlevel| 0|8.4.6
LOG BQ|tmm0|pid| 0|1
LOG BQ|tmm0|platform| 0|tmmVersion 26 osVersion 21.1.0 byteOrder littleEndian machine bigip.bitwisecook.org platform unix os BIG-IP wordSize 8
LOG BQ|tmm0|tcl_patchLevel| 0|1 8.4.6
LOG BQ|tmm0|tclversion| 0|8.4
LOG BQ|tmm0|vartype-scalar| 0|{bq_v int}
LOG BQ|tmm0|vartype| 0|{tcl_platform {NOT FOUND}}
LOG BQ|tmm1|children#0|0|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1 ::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS ::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG ::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL ::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLIC
LOG BQ|tmm1|children#1|0|Y ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS ::X509 ::XLAT ::XML ::gtm ::listen ::relate ::static
LOG BQ|tmm1|commands#0|0|active_members active_nodes after append array b64decode b64encode binary break call case catch class client_addr client_port clientside clock clone close concat connect continue cpu crc32 decode_uri discard domain drop eof error eval event expr fasthash fblocked fcopy fileevent findclass findstr flush for foreach format forward getfield gets global htonl htons http_close http_cookie http_header http_host http_method http_uri http_version if ifile incr info interp ip_addr ip_protocol ip_tos ip_ttl join lappend lasthop lindex link_qos linsert list listen llength llookup log lrange lreplace lsearch lset lsort matchclass mcget md5 members namespace nexthop node nodes ntohl ntohs package peer pe
LOG BQ|tmm1|commands#1|0|m_dtos persist pid pool proc puts rateclass read recv redirect regexp regsub reject relate_client relate_server rename return rmd160 scan scope_exists seek send server_addr server_port serverside session set sha1 sha256 sha384 sha512 sharedvar snat snatpool split string subst substr switch table tcpdump tell time trace traffic_group translate unset update uplevel upvar urlcatblindquery urlcatquery use variable virtual vlan_id vwait whereis while
LOG BQ|tmm1|done|1
LOG BQ|tmm1|encoding| 1|invalid command name "encoding"
LOG BQ|tmm1|executable| 0|
LOG BQ|tmm1|hostname| 0|bigip.bitwisecook.org
LOG BQ|tmm1|library| 1|no library has been specified for Tcl
LOG BQ|tmm1|loaded| 0|
LOG BQ|tmm1|namespace| 0|:: 0
LOG BQ|tmm1|ncommands| 0|152
LOG BQ|tmm1|patchlevel| 0|8.4.6
LOG BQ|tmm1|pid| 0|1
LOG BQ|tmm1|platform| 0|tmmVersion 26 osVersion 21.1.0 byteOrder littleEndian machine bigip.bitwisecook.org platform unix os BIG-IP wordSize 8
LOG BQ|tmm1|tcl_patchLevel| 0|1 8.4.6
LOG BQ|tmm1|tclversion| 0|8.4
LOG BQ|tmm1|vartype-scalar| 0|{bq_v int}
LOG BQ|tmm1|vartype| 0|{tcl_platform {NOT FOUND}}
LOG BQ|tmm2|children#0|0|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1 ::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS ::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG ::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL ::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLIC
LOG BQ|tmm2|children#1|0|Y ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS ::X509 ::XLAT ::XML ::gtm ::listen ::relate ::static
LOG BQ|tmm2|commands#0|0|active_members active_nodes after append array b64decode b64encode binary break call case catch class client_addr client_port clientside clock clone close concat connect continue cpu crc32 decode_uri discard domain drop eof error eval event expr fasthash fblocked fcopy fileevent findclass findstr flush for foreach format forward getfield gets global htonl htons http_close http_cookie http_header http_host http_method http_uri http_version if ifile incr info interp ip_addr ip_protocol ip_tos ip_ttl join lappend lasthop lindex link_qos linsert list listen llength llookup log lrange lreplace lsearch lset lsort matchclass mcget md5 members namespace nexthop node nodes ntohl ntohs package peer pe
LOG BQ|tmm2|commands#1|0|m_dtos persist pid pool proc puts rateclass read recv redirect regexp regsub reject relate_client relate_server rename return rmd160 scan scope_exists seek send server_addr server_port serverside session set sha1 sha256 sha384 sha512 sharedvar snat snatpool split string subst substr switch table tcpdump tell time trace traffic_group translate unset update uplevel upvar urlcatblindquery urlcatquery use variable virtual vlan_id vwait whereis while
LOG BQ|tmm2|done|1
LOG BQ|tmm2|encoding| 1|invalid command name "encoding"
LOG BQ|tmm2|executable| 0|
LOG BQ|tmm2|hostname| 0|bigip.bitwisecook.org
LOG BQ|tmm2|library| 1|no library has been specified for Tcl
LOG BQ|tmm2|loaded| 0|
LOG BQ|tmm2|namespace| 0|:: 0
LOG BQ|tmm2|ncommands| 0|152
LOG BQ|tmm2|patchlevel| 0|8.4.6
LOG BQ|tmm2|pid| 0|1
LOG BQ|tmm2|platform| 0|tmmVersion 26 osVersion 21.1.0 byteOrder littleEndian machine bigip.bitwisecook.org platform unix os BIG-IP wordSize 8
LOG BQ|tmm2|tcl_patchLevel| 0|1 8.4.6
LOG BQ|tmm2|tclversion| 0|8.4
LOG BQ|tmm2|vartype-scalar| 0|{bq_v int}
LOG BQ|tmm2|vartype| 0|{tcl_platform {NOT FOUND}}
LOG BQ|tmm3|children#0|0|::AAA ::ACCESS ::ACCESS2 ::ACL ::ADAPT ::ADFS_PROXY ::AES ::AFM ::ANTIFRAUD ::APM ::ASM ::ASN1 ::AUTH ::AVR ::BIGPROTO ::BIGTCP ::BOTDEFENSE ::BWC ::CACHE ::CATEGORY ::CGC ::CLASSIFICATION ::CLASSIFY ::COMPRESS ::CONNECTOR ::CRYPTO ::DATAGRAM ::DECOMPRESS ::DEMANGLE ::DHCP ::DHCPv4 ::DHCPv6 ::DIAG ::DIAMETER ::DNS ::DNSMSG ::DOSL7 ::DSLITE ::ECA ::FIX ::FLOW ::FLOWTABLE ::FTP ::GENERICMESSAGE ::GTP ::GZIP ::HA ::HSL ::HTML ::HTTP ::HTTP2 ::ICAP ::IKE ::ILX ::IMAP ::IP ::IPFIX ::ISESSION ::ISTATS ::IVS_ENTRY ::JSON ::L7CHECK ::LB ::LDAP ::LIBUV ::LINE ::LINK ::LSN ::MESSAGE ::MQTT ::MR ::NAME ::NETFLOW ::NETWORKACCESS ::NSH ::NTLM ::NULL ::OAUTHPLUGIN ::OFFBOX ::ONECONNECT ::PCP ::PEM ::POLIC
LOG BQ|tmm3|children#1|0|Y ::POP3 ::PPP ::PPTP ::PROFILE ::PROTOCOL_INSPECTION ::PSC ::PSM ::QOE ::QUIC ::RADIUS ::RESOLV ::RESOLVER ::REST ::REWRITE ::RISK ::ROUTE ::RTSP ::SAAS ::SCTP ::SDP ::SIP ::SIPALG ::SMTPS ::SOCKS ::SSE ::SSL ::STATS ::STREAM ::TAP ::TCP ::TMIREQLOG ::TMM ::UDP ::URI ::VALIDATE ::VDI ::VPN ::WAM ::WEBSSH ::WEBSSO ::WS ::X509 ::XLAT ::XML ::gtm ::listen ::relate ::static
LOG BQ|tmm3|commands#0|0|active_members active_nodes after append array b64decode b64encode binary break call case catch class client_addr client_port clientside clock clone close concat connect continue cpu crc32 decode_uri discard domain drop eof error eval event expr fasthash fblocked fcopy fileevent findclass findstr flush for foreach format forward getfield gets global htonl htons http_close http_cookie http_header http_host http_method http_uri http_version if ifile incr info interp ip_addr ip_protocol ip_tos ip_ttl join lappend lasthop lindex link_qos linsert list listen llength llookup log lrange lreplace lsearch lset lsort matchclass mcget md5 members namespace nexthop node nodes ntohl ntohs package peer pe
LOG BQ|tmm3|commands#1|0|m_dtos persist pid pool proc puts rateclass read recv redirect regexp regsub reject relate_client relate_server rename return rmd160 scan scope_exists seek send server_addr server_port serverside session set sha1 sha256 sha384 sha512 sharedvar snat snatpool split string subst substr switch table tcpdump tell time trace traffic_group translate unset update uplevel upvar urlcatblindquery urlcatquery use variable virtual vlan_id vwait whereis while
LOG BQ|tmm3|done|1
LOG BQ|tmm3|encoding| 1|invalid command name "encoding"
LOG BQ|tmm3|executable| 0|
LOG BQ|tmm3|hostname| 0|bigip.bitwisecook.org
LOG BQ|tmm3|library| 1|no library has been specified for Tcl
LOG BQ|tmm3|loaded| 0|
LOG BQ|tmm3|namespace| 0|:: 0
LOG BQ|tmm3|ncommands| 0|152
LOG BQ|tmm3|patchlevel| 0|8.4.6
LOG BQ|tmm3|pid| 0|1
LOG BQ|tmm3|platform| 0|tmmVersion 26 osVersion 21.1.0 byteOrder littleEndian machine bigip.bitwisecook.org platform unix os BIG-IP wordSize 8
LOG BQ|tmm3|tcl_patchLevel| 0|1 8.4.6
LOG BQ|tmm3|tclversion| 0|8.4
LOG BQ|tmm3|vartype-scalar| 0|{bq_v int}
LOG BQ|tmm3|vartype| 0|{tcl_platform {NOT FOUND}}
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above and its message. `RUN` is the exit status of the command that executed it. `OUT` is a standard-output line and `CREATE` is the `tmsh create sys application service` that created the iApp service (which runs the implementation once; its lines are `LOG(create)`), and `RUN` then the `execute-action definition` that ran it again. `LOG` a line the context wrote (`/var/log/ltm` for TMM, the probe's own output file for iApp and iCall, because scriptd throttles `tmsh::log` after a few messages per invocation), from the `BQ|` tag onward; `BQ|<context>|<label>|<catch code>|<result>` is one probe, with line breaks in the result replaced by ` / `. A label with `#<n>` is chunk n of a long result. `SCRIPTD` is another scriptd line from the same interval.
