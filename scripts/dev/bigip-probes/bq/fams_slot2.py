"""Slot 2 families (bnc2_): UDP, DHCPv6, RADIUS, XLAT, LINE, DIAG, message routing."""

UDP_TRAFFIC = (
    "printf 'bnq-udp-payload' | nc -u -w1 @VIP@ @PORT@ >/dev/null 2>&1 || true"
)
with open(__file__.replace("fams_slot2.py", "udp_peers_slot2.py")) as _file_stream:
    UDP_SHIP = (
        "cp /dev/null /dev/null; cat > /var/tmp/bnc2_udp.py <<'PY'\n"
        + _file_stream.read()
        + "\nPY"
    )
TCP_TRAFFIC = "curl -sS -m5 -o /dev/null 'http://@VIP@:@PORT@/a?q=1' || true"


def udp_send(kind):
    return f"python3 /var/tmp/bnc2_udp.py {kind} @VIP@ @PORT@ >/dev/null 2>&1 || true"


UDPDOWN = "rm -f /var/tmp/bnc2_udp.py"
with open(__file__.replace("fams_slot2.py", "msg_peers_slot2.py")) as _file_stream:
    MSG_SHIP = (
        "cat > /var/tmp/bnc2_msg_peers.py <<'PY'\n" + _file_stream.read() + "\nPY\n"
    )


def peer_start(mode, port):
    return (
        MSG_SHIP
        + f"(nohup python3 /var/tmp/bnc2_msg_peers.py {mode} {port} /var/tmp/bnc2_peer{port}.log >/dev/null 2>&1 &) ; sleep 1"
    )


PEER_STOP = "pkill -f 'python[3] /var/tmp/bnc2_msg_peers'; rm -f /var/tmp/bnc2_msg_peers.py /var/tmp/bnc2_peer*.log"
FAMS = {
    "S2_UDP": {
        "ns": ["UDP::drop", "UDP::hold", "UDP::mss", "UDP::payload", "UDP::release"],
        "event": "CLIENT_ACCEPTED",
        "profiles": "udp {}",
        "traffic": UDP_TRAFFIC,
        "events": {"UDP::release": "SERVER_CONNECTED"},
    },
    "S2_XLAT": {
        "ns": ["XLAT::src_addr", "XLAT::src_port"],
        "event": "SA_PICKED",
        "profiles": "tcp {} http {}",
        "traffic": TCP_TRAFFIC,
    },
    "S2_LINE": {
        "ns": ["LINE::get", "DIAG::test"],
        "event": "CLIENT_LINE",
        "profiles": "tcp {}",
        "traffic": "printf 'hello line\\r\\nsecond\\r\\n' | nc -w2 @VIP@ @PORT@ >/dev/null 2>&1 || true",
        "events": {"DIAG::test": "CLIENT_ACCEPTED"},
    },
    "S2_RADIUS": {
        "ns": ["RADIUS::subscriber"],
        "event": "CLIENT_ACCEPTED",
        "profiles": "udp {} /Common/radiusLB {}",
        "client_setup": UDP_SHIP,
        "client_teardown": UDPDOWN,
        "traffic": udp_send("radius-auth"),
        "events": {},
    },
    "S2_DHCPV6": {
        "event": "CLIENT_DATA",
        "ns": [
            "DHCPv6::hop_count",
            "DHCPv6::link_address",
            "DHCPv6::msg_type",
            "DHCPv6::option",
            "DHCPv6::peer_address",
            "DHCPv6::transaction_id",
        ],
        "profiles": "/Common/dhcpv6_fwd {}",
        "ip_protocol": "udp",
        "client_setup": UDP_SHIP,
        "client_teardown": UDPDOWN,
        "traffic": udp_send("dhcpv6-relay"),
    },
    "S2_LINE_FTP": {
        "ns": ["LINE::get"],
        "only": ["LINE::get"],
        "event": "CLIENT_LINE",
        "profiles": "tcp {} /Common/ftp {}",
        "traffic": "printf 'hello line\\r\\nsecond\\r\\n' | nc -w2 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "S2_LINE_FIX": {
        "ns": ["LINE::get"],
        "only": ["LINE::get"],
        "event": "CLIENT_LINE",
        "profiles": "tcp {} /Common/fix {}",
        "traffic": "printf 'hello line\\r\\nsecond\\r\\n' | nc -w2 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "S2_LINE_RTSP": {
        "ns": ["LINE::get"],
        "only": ["LINE::get"],
        "event": "CLIENT_LINE",
        "profiles": "tcp {} /Common/rtsp {}",
        "traffic": "printf 'hello line\\r\\nsecond\\r\\n' | nc -w2 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "S2_LINE_SMTPS": {
        "ns": ["LINE::get"],
        "only": ["LINE::get"],
        "event": "CLIENT_LINE",
        "profiles": "tcp {} /Common/smtps {}",
        "traffic": "printf 'hello line\\r\\nsecond\\r\\n' | nc -w2 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "S2_LINE_SOCKS": {
        "ns": ["LINE::get"],
        "only": ["LINE::get"],
        "event": "CLIENT_LINE",
        "profiles": "tcp {} /Common/socks {}",
        "traffic": "printf 'hello line\\r\\nsecond\\r\\n' | nc -w2 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "S2_MQTT": {
        "hex": True,
        "no_pool": True,
        "no_snat": True,
        "ns": ["MQTT::message"],
        "event": "MQTT_CLIENT_INGRESS",
        "profiles": "tcp {} /Common/mqttsession {} /Common/@P@mqr {}",
        "ship_peers": True,
        "setup": [
            """ltm pool /Common/@P@mpool {
 members { @CLIENT@:19940 { address @CLIENT@ } }
 monitor none
}
ltm message-routing mqtt transport-config /Common/@P@mtc {
 profiles { tcp { } /Common/mqttsession { } }
}
ltm message-routing mqtt peer /Common/@P@mpeer {
 pool /Common/@P@mpool
 transport-config /Common/@P@mtc
}
ltm message-routing mqtt route /Common/@P@mroute {
 peer /Common/@P@mpeer
}
ltm message-routing mqtt profile router /Common/@P@mqr {
 defaults-from /Common/mqttrouter
 route /Common/@P@mroute
}
"""
        ],
        "objects": [
            ("ltm message-routing mqtt profile router", "/Common/@P@mqr"),
            ("ltm message-routing mqtt route", "/Common/@P@mroute"),
            ("ltm message-routing mqtt peer", "/Common/@P@mpeer"),
            ("ltm message-routing mqtt transport-config", "/Common/@P@mtc"),
            ("ltm pool", "/Common/@P@mpool"),
        ],
        "client_setup": "(nohup python3 /var/tmp/@P@proto_peers.py mqtt-broker 19940 /var/tmp/@P@mqtt.log >/dev/null 2>&1 &) ; sleep 1",
        "client_teardown": "pkill -f 'python[3] /var/tmp/@P@proto_peers'; rm -f /var/tmp/@P@mqtt.log /var/tmp/@P@pub.out",
        "traffic": "python3 /var/tmp/@P@proto_peers.py mqtt-publish @VIP@ @PORT@ 61fffec3a97a >/var/tmp/@P@pub.out 2>&1 || true",
    },
    "S2_SIP": {
        "no_pool": True,
        "no_snat": True,
        "ns": ["SIP::message", "SIP::route_status"],
        "event": "SIP_REQUEST",
        "profiles": "tcp {} /Common/sipsession {} /Common/@P@sr {}",
        "ship_peers": True,
        "events": {"SIP::route_status": "SIP_RESPONSE_SEND"},
        "setup": [
            """ltm pool /Common/@P@spool {
 members { @CLIENT@:19941 { address @CLIENT@ } }
 monitor none
}
ltm message-routing sip transport-config /Common/@P@stc {
 profiles { tcp { } /Common/sipsession { } }
 source-address-translation { type automap }
}
ltm message-routing sip peer /Common/@P@speer {
 pool /Common/@P@spool
 transport-config /Common/@P@stc
}
ltm message-routing sip route /Common/@P@sroute {
 peers { /Common/@P@speer }
}
ltm message-routing sip profile router /Common/@P@sr {
 defaults-from /Common/siprouter
 routes { /Common/@P@sroute }
}
"""
        ],
        "objects": [
            ("ltm message-routing sip profile router", "/Common/@P@sr"),
            ("ltm message-routing sip route", "/Common/@P@sroute"),
            ("ltm message-routing sip peer", "/Common/@P@speer"),
            ("ltm message-routing sip transport-config", "/Common/@P@stc"),
            ("ltm pool", "/Common/@P@spool"),
        ],
        "client_setup": peer_start("sip-answer", 19941),
        "client_teardown": PEER_STOP,
        "traffic": "printf 'INVITE sip:bq@ex SIP/2.0\\r\\nVia: SIP/2.0/TCP @CLIENT@:5060;branch=z9hG4bKbnc2\\r\\nMax-Forwards: 70\\r\\nFrom: <sip:a@x>;tag=1\\r\\nTo: <sip:bq@ex>\\r\\nCall-ID: bnc2\\r\\nCSeq: 1 INVITE\\r\\nContent-Length: 0\\r\\n\\r\\n' | (cat; sleep 2) | nc -w4 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "S2_DIAM": {
        "only": ["DIAMETER::message"],
        "no_pool": True,
        "no_snat": True,
        "hexcmds": ["DIAMETER::message"],
        "ns": [
            "DIAMETER::is_retransmission",
            "DIAMETER::message",
            "DIAMETER::retransmission_reason",
            "DIAMETER::route_status",
            "DIAMETER::skip_capabilities_exchange",
        ],
        "event": "DIAMETER_INGRESS",
        "profiles": "tcp {} /Common/@P@ds {} /Common/@P@dr {}",
        "events": {
            "DIAMETER::route_status": "DIAMETER_EGRESS",
            "DIAMETER::retransmission_reason": "DIAMETER_EGRESS",
            "DIAMETER::skip_capabilities_exchange": "CLIENT_ACCEPTED",
        },
        "extra_rule": "when MR_INGRESS { }\nwhen MR_EGRESS { }\n",
        "setup": [
            """ltm pool /Common/@P@dpool {
 members { @CLIENT@:19942 { address @CLIENT@ } }
 monitor none
}
ltm message-routing diameter profile session /Common/@P@ds {
 defaults-from /Common/diametersession
 origin-host bigip.bnq.example
 origin-realm bnq.example
 auth-application-id 4
}
ltm message-routing diameter transport-config /Common/@P@dtc {
 profiles { tcp { } /Common/@P@ds { } }
 source-address-translation { type automap }
}
ltm message-routing diameter peer /Common/@P@dpeer {
 pool /Common/@P@dpool
 transport-config /Common/@P@dtc
}
ltm message-routing diameter route /Common/@P@droute {
 peers { /Common/@P@dpeer }
}
ltm message-routing diameter profile router /Common/@P@dr {
 defaults-from /Common/diameterrouter
 routes { /Common/@P@droute }
}
"""
        ],
        "objects": [
            ("ltm message-routing diameter profile router", "/Common/@P@dr"),
            ("ltm message-routing diameter route", "/Common/@P@droute"),
            ("ltm message-routing diameter peer", "/Common/@P@dpeer"),
            ("ltm message-routing diameter transport-config", "/Common/@P@dtc"),
            ("ltm message-routing diameter profile session", "/Common/@P@ds"),
            ("ltm pool", "/Common/@P@dpool"),
        ],
        "client_setup": peer_start("diameter-answer", 19942),
        "client_teardown": PEER_STOP,
        "traffic": "python3 /var/tmp/bnc2_msg_peers.py diameter-client @VIP@ @PORT@ >/var/tmp/bnc2_dcli.out 2>&1 || true",
    },
    "S2_GEN": {
        "no_pool": True,
        "ns": [
            "GENERICMESSAGE::peer",
            "MR::connect_back_port",
            "MR::equivalent_transport",
        ],
        "event": "CLIENT_ACCEPTED",
        "profiles": "tcp {} /Common/@P@gprot {} /Common/@P@gr {}",
        "extra_rule": "when GENERICMESSAGE_INGRESS {\n if { [clientside] } {\n GENERICMESSAGE::message is_request true\n GENERICMESSAGE::message dst bnc2-backend\n }\n}\nwhen GENERICMESSAGE_EGRESS { }\n",
        "setup": [
            """ltm pool /Common/@P@gpool {
 members { @CLIENT@:19943 { address @CLIENT@ } }
 monitor none
}
ltm message-routing generic protocol /Common/@P@gprot {
 defaults-from /Common/genericmsg
 message-terminator %0A
}
ltm message-routing generic transport-config /Common/@P@gtc {
 ip-protocol tcp
 profiles { /Common/@P@gprot { } tcp { } }
}
ltm message-routing generic peer /Common/@P@gpeer {
 pool /Common/@P@gpool
 transport-config /Common/@P@gtc
}
ltm message-routing generic route /Common/@P@groute {
 peers { /Common/@P@gpeer }
}
ltm message-routing generic router /Common/@P@gr {
 defaults-from /Common/messagerouter
 routes { /Common/@P@groute }
}
"""
        ],
        "objects": [
            ("ltm message-routing generic router", "/Common/@P@gr"),
            ("ltm message-routing generic route", "/Common/@P@groute"),
            ("ltm message-routing generic peer", "/Common/@P@gpeer"),
            ("ltm message-routing generic transport-config", "/Common/@P@gtc"),
            ("ltm message-routing generic protocol", "/Common/@P@gprot"),
            ("ltm pool", "/Common/@P@gpool"),
        ],
        "client_setup": peer_start("echo", 19943),
        "client_teardown": PEER_STOP,
        "traffic": "python3 /var/tmp/bnc2_msg_peers.py generic-client @VIP@ @PORT@ >/var/tmp/bnc2_gcli.out 2>&1 || true",
    },
    "S2_RADIUS2": {
        "ns": ["RADIUS::subscriber"],
        "event": "RADIUS_AAA_ACCT_REQUEST",
        "profiles": "udp {} /Common/radiusLB-subscriber-aware {}",
        "client_setup": UDP_SHIP,
        "client_teardown": UDPDOWN,
        "traffic": udp_send("radius-acct"),
    },
    "S2_DHCPV6V6": {
        "no_pool": True,
        "no_snat": True,
        "dest": "fd00:9:24::1234.@PORT@",
        "mask": "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff",
        "ns": [
            "DHCPv6::hop_count",
            "DHCPv6::link_address",
            "DHCPv6::msg_type",
            "DHCPv6::option",
            "DHCPv6::peer_address",
            "DHCPv6::transaction_id",
        ],
        "event": "CLIENT_DATA",
        "profiles": "/Common/dhcpv6_fwd {}",
        "ip_protocol": "udp",
        "setup": [
            "net self /Common/@P@self6 {\n address fd00:9:24::24/64\n vlan /Common/internal\n allow-service none\n traffic-group /Common/traffic-group-local-only\n}\n"
        ],
        "objects": [("net self", "/Common/@P@self6")],
        "client_setup": UDP_SHIP
        + "\nip -6 addr add fd00:9:24::80/64 dev eth0 2>&1; sleep 2",
        "client_teardown": "ip -6 addr del fd00:9:24::80/64 dev eth0; " + UDPDOWN,
        "traffic": "python3 /var/tmp/bnc2_udp.py dhcpv6-relay fd00:9:24::1234 @PORT@ >/var/tmp/bnc2_d6.out 2>&1 || true",
    },
}
FAMS["S2_DHCPV6V6S"] = dict(
    FAMS["S2_DHCPV6V6"],
    ns=[
        "DHCPv6::msg_type",
        "DHCPv6::transaction_id",
        "DHCPv6::option",
        "DHCPv6::hop_count",
    ],
    traffic="python3 /var/tmp/bnc2_udp.py dhcpv6-solicit fd00:9:24::1234 @PORT@ >/var/tmp/bnc2_d6.out 2>&1 || true",
)

# ---- S2G_ families: run-time gap filling ----
FAMS["S2G_DIAM"] = dict(
    FAMS["S2_DIAM"],
    ns=["DIAMETER::session"],
    only=None,
    hexcmds=[],
    hex=False,
    events={},
    event="DIAMETER_INGRESS",
)
FAMS["S2G_DIAM_EG"] = dict(FAMS["S2G_DIAM"], event="DIAMETER_EGRESS")
SDP_INVITE = (
    "printf 'INVITE sip:bq@ex SIP/2.0\\r\\nVia: SIP/2.0/TCP @CLIENT@:5060;branch=z9hG4bKbnc2\\r\\nMax-Forwards: 70\\r\\nFrom: <sip:a@x>;tag=1\\r\\nTo: <sip:bq@ex>\\r\\nCall-ID: bnc2sdp\\r\\nCSeq: 1 INVITE\\r\\n"
    "Content-Type: application/sdp\\r\\nContent-Length: 79\\r\\n\\r\\nv=0\\r\\no=bq 2890844526 2890842807 IN IP4 192.168.9.80\\r\\ns=-\\r\\nc=IN IP4 192.168.9.80\\r\\nt=0 0\\r\\nm=audio 49170 RTP/AVP 0\\r\\n'"
    " | (cat; sleep 2) | nc -w4 @VIP@ @PORT@ >/dev/null 2>&1 || true"
)
FAMS["S2G_SDP"] = dict(
    FAMS["S2_SIP"],
    ns=["SDP::session_id"],
    only=None,
    events={},
    event="SIP_REQUEST",
    traffic=SDP_INVITE,
)
FAMS["S2G_SDP_DONE"] = dict(FAMS["S2G_SDP"], event="SIP_REQUEST_DONE")
FAMS["S2G_GEN"] = dict(
    FAMS["S2_GEN"],
    ns=["GENERICMESSAGE::route"],
    event="GENERICMESSAGE_INGRESS",
    extra_rule="when GENERICMESSAGE_EGRESS { }\n",
)

with open(__file__.replace("fams_slot2.py", "mqtt_peers_s2g.py")) as _file_stream:
    MQ_SHIP = "cat > /var/tmp/bnc2_mq.py <<'PY'\n" + _file_stream.read() + "\nPY\n"
MQ_START = (
    MQ_SHIP
    + "(nohup python3 /var/tmp/bnc2_mq.py broker 19940 /var/tmp/bnc2_mq.log >/dev/null 2>&1 &) ; sleep 1"
)
MQ_STOP = "pkill -f 'python[3] /var/tmp/bnc2_mq'; rm -f /var/tmp/bnc2_mq.py /var/tmp/bnc2_mq.log /var/tmp/bnc2_mq.out"


def mq_cli(mode):
    return f"python3 /var/tmp/bnc2_mq.py client @VIP@ @PORT@ {mode} >/var/tmp/bnc2_mq.out 2>&1 || true"


_mq = dict(
    FAMS["S2_MQTT"],
    ns=["MQTT::return_code_list"],
    only=None,
    hex=False,
    ship_peers=False,
    events={},
    client_setup=MQ_START,
    client_teardown=MQ_STOP,
)
FAMS["S2G_MQ_SUBACK"] = dict(_mq, event="MQTT_SERVER_INGRESS", traffic=mq_cli("sub2"))
FAMS["S2G_MQ_SUBACK_C"] = dict(_mq, event="MQTT_CLIENT_EGRESS", traffic=mq_cli("sub2"))
FAMS["S2G_MQ_REL"] = dict(
    _mq,
    ns=["MQTT::release"],
    event="MQTT_CLIENT_DATA",
    traffic=mq_cli("pub0"),
    extra_rule='when MQTT_CLIENT_INGRESS { if {[MQTT::type] eq "PUBLISH"} { MQTT::collect 4 } }\n',
)
FAMS["S2G_MQ_REL2"] = dict(FAMS["S2G_MQ_REL"], traffic=mq_cli("pub2"))

FAMS["S2G_SOCKS"] = {
    "ns": ["SOCKS::version"],
    "event": "SOCKS_REQUEST",
    "profiles": "tcp {} /Common/socks {}",
    "traffic": "curl -sS -m5 -o /dev/null --socks5 @VIP@:@PORT@ http://@CLIENT@:19913/ || true",
}
FAMS["S2G_SOCKS4"] = dict(
    FAMS["S2G_SOCKS"],
    traffic="curl -sS -m5 -o /dev/null --socks4 @VIP@:@PORT@ http://@CLIENT@:19913/ || true",
)
FAMS["S2G_SOCKS4A"] = dict(
    FAMS["S2G_SOCKS"],
    traffic="curl -sS -m5 -o /dev/null --socks4a @VIP@:@PORT@ http://@CLIENT@:19913/ || true",
)
_sk = {
    "profiles": "tcp {} /Common/@P@socks {}",
    "setup": [
        "net dns-resolver /Common/@P@dnsr { }\n",
        "ltm profile socks /Common/@P@socks { defaults-from /Common/socks dns-resolver /Common/@P@dnsr }\n",
    ],
    "objects": [
        ("ltm profile socks", "/Common/@P@socks"),
        ("net dns-resolver", "/Common/@P@dnsr"),
    ],
}
for _n in ("S2G_SOCKS", "S2G_SOCKS4", "S2G_SOCKS4A"):
    FAMS[_n].update(_sk)

FAMS["S2G_DHCPV6"] = dict(
    FAMS["S2_DHCPV6V6"], ns=["DHCPv6::drop", "DHCPv6::reject"], event="CLIENT_DATA"
)

D4_PY = (
    "import socket,struct,sys\n"
    "p=bytes([1,1,6,0])+struct.pack('>IHH',0x1234,0,0x8000)+b'\\0'*16+bytes.fromhex('020000000001')+b'\\0'*10+b'\\0'*192+b'\\x63\\x82\\x53\\x63'+bytes([53,1,1,255])\n"
    "s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);s.settimeout(2);s.sendto(p,(sys.argv[1],int(sys.argv[2])))\n"
    "try: print('REPLY',s.recv(2048).hex())\n"
    "except OSError as e: print('NOREPLY',e)\n"
)
FAMS["S2G_DHCPV4"] = {
    "no_pool": True,
    "no_snat": True,
    "ns": ["DHCPv4::drop", "DHCPv4::reject"],
    "event": "CLIENT_DATA",
    "profiles": "/Common/dhcpv4_fwd {}",
    "ip_protocol": "udp",
    "client_setup": "cat > /var/tmp/bnc2_d4.py <<'PY'\n" + D4_PY + "PY\n",
    "client_teardown": "rm -f /var/tmp/bnc2_d4.py /var/tmp/bnc2_d4.out",
    "traffic": "python3 /var/tmp/bnc2_d4.py @VIP@ @PORT@ >/var/tmp/bnc2_d4.out 2>&1 || true",
}

FAMS["S2G_DGRAM6"] = dict(
    FAMS["S2_DHCPV6V6"], ns=["DATAGRAM::ip6"], event="CLIENT_DATA", profiles="udp {}"
)

FAMS["S2G_XLAT_CA"] = {
    "ns": ["XLAT::listen"],
    "event": "CLIENT_ACCEPTED",
    "profiles": "tcp {}",
    "traffic": TCP_TRAFFIC,
}
FAMS["S2G_XLAT_SC"] = dict(
    FAMS["S2G_XLAT_CA"], event="SERVER_CONNECTED", profiles="tcp {} http {}"
)
FAMS["S2G_FLOW_SC"] = {
    "ns": ["FLOW::create_related"],
    "event": "SERVER_CONNECTED",
    "profiles": "tcp {} http {}",
    "traffic": TCP_TRAFFIC,
}
FAMS["S2G_FLOW_CA"] = dict(FAMS["S2G_FLOW_SC"], event="CLIENT_ACCEPTED")

FAMS["S2G_ACL"] = {
    "ns": ["ACL::action"],
    "event": "FLOW_INIT",
    "profiles": "/Common/fastL4 {}",
    "traffic": TCP_TRAFFIC,
}

FAMS["S2G_ASM"] = {
    "ns": ["ASM::raise"],
    "event": "ASM_REQUEST_DONE",
    "profiles": "tcp {} http {} websecurity {}",
    "vs_extra": " policies { /Common/@P@asm_ltm { } }\n",
    "traffic": TCP_TRAFFIC,
    "wait": 4,
}
FAMS["S2G_ASM_HR"] = dict(FAMS["S2G_ASM"], event="HTTP_REQUEST")

FAMS["S2G_ASM2"] = {
    "ns": ["ASM::raise"],
    "event": "ASM_REQUEST_DONE",
    "profiles": "tcp {} http {} websecurity {}",
    "extra_rule": "when HTTP_REQUEST { ASM::enable /Common/__tcl_lsp_evtflow_egh_asm_blocking }\n",
    "traffic": TCP_TRAFFIC,
    "wait": 4,
}

FAMS["S2G_TAP"] = {
    "ns": ["TAP::action", "TAP::insight", "TAP::insight_requested", "TAP::score"],
    "only": ["TAP::action", "TAP::insight_requested", "TAP::score"],
    "event": "TAP_REQUEST",
    "profiles": "tcp {} http {} /Common/@P@bd {}",
    "events": {"TAP::insight_requested": "HTTP_REQUEST"},
    "setup": [
        "security bot-defense profile /Common/@P@bd { defaults-from /Common/bot-defense-device-id-generate-before-access enforcement-mode blocking }\n"
    ],
    "objects": [("security bot-defense profile", "/Common/@P@bd")],
    "traffic": "curl -sS -m5 -o /dev/null -A 'Mozilla/5.0' 'http://@VIP@:@PORT@/a?q=1' || true",
}

FAMS["S2G_ACCESS2"] = {
    "ns": ["ACCESS2::access2_proc"],
    "event": "ACCESS_POLICY_COMPLETED",
    "profiles": "tcp {} clientssl { context clientside } http {} /Common/__tcl_lsp_evtflow_efd_apm_allow {}",
    "traffic": "rm -f /tmp/@P@cj; curl -sk -m10 -L -c /tmp/@P@cj -b /tmp/@P@cj -o /dev/null 'https://@VIP@:@PORT@/a'; rm -f /tmp/@P@cj",
    "wait": 4,
}
FAMS["S2G_ACCESS2_SS"] = dict(
    FAMS["S2G_ACCESS2"], event="ACCESS2_POLICY_EXPRESSION_EVAL"
)
FAMS["S2G_ACCESS2_HR"] = dict(FAMS["S2G_ACCESS2"], event="HTTP_REQUEST")

for _n, _t in (
    ("A", "\\n"),
    ("B", "no-response yes"),
    ("C", "message-terminator %0A max-message-size 1000 transaction-timeout 5"),
):
    FAMS["S2G_GEN_T" + _n] = dict(
        FAMS["S2G_GEN"],
        setup=[
            x.replace(
                "message-terminator %0A",
                _t if _n != "A" else "message-terminator " + _t,
            )
            for x in FAMS["S2G_GEN"]["setup"]
        ],
    )

FAMS["S2G_GEN2"] = dict(FAMS["S2G_GEN_TA"])
