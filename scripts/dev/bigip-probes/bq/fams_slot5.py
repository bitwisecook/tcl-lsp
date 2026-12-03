# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Slot-5 families (bnc5_): MR::equivalent_transport fixed objects, DOSL7::enable, LINE::get, REWRITE portal, AFM, AVR.
Use with argspec_proto.py --fams fams_slot5."""

H = "curl -sS -m8 -o /dev/null 'http://@VIP@:@PORT@/a?q=1'"
with open(__file__.replace("fams_slot5.py", "msg_peers_slot2.py")) as _file_stream:
    MSG_SHIP = (
        "cat > /var/tmp/bnc5_msg_peers.py <<'PY'\n" + _file_stream.read() + "\nPY\n"
    )
PEER_START = MSG_SHIP + (
    "(setsid nohup python3 /var/tmp/bnc5_msg_peers.py echo 19990 /var/tmp/bnc5_peer19990.log "
    ">/dev/null 2>&1 &) ; sleep 1"
)
PEER_STOP = "pkill -f 'python[3] /var/tmp/bnc5_msg_peers'; rm -f /var/tmp/bnc5_msg_peers.py /var/tmp/bnc5_peer*.log"
LINE_TRAFFIC = "printf 'hello line\\r\\nsecond\\r\\n' | nc -w2 @VIP@ @PORT@ >/dev/null 2>&1 || true"

# Generic message routing; /Common/bnc_virtual and /Common/bnc_transport_config are the fixed names the generated
# MR::equivalent_transport cases reference (created here, deleted after the run).
MR_SETUP = """ltm pool /Common/@P@gpool {
 members { @CLIENT@:19990 { address @CLIENT@ } }
 monitor none
}
ltm message-routing generic protocol /Common/@P@gprot {
 defaults-from /Common/genericmsg
 message-terminator %0A
}
ltm message-routing generic transport-config /Common/bnc_transport_config {
 ip-protocol tcp
 profiles { /Common/@P@gprot { } tcp { } }
}
ltm message-routing generic peer /Common/@P@gpeer {
 pool /Common/@P@gpool
 transport-config /Common/bnc_transport_config
}
ltm message-routing generic route /Common/@P@groute {
 peers { /Common/@P@gpeer }
}
ltm message-routing generic router /Common/@P@gr {
 defaults-from /Common/messagerouter
 routes { /Common/@P@groute }
}
ltm virtual /Common/bnc_virtual {
 destination @VIP@:19935
 mask 255.255.255.255
 ip-protocol tcp
 profiles { tcp { } /Common/@P@gprot { } /Common/@P@gr { } }
 source-address-translation { type automap }
}
"""
MR_OBJECTS = [
    ("ltm virtual", "/Common/bnc_virtual"),
    ("ltm message-routing generic router", "/Common/@P@gr"),
    ("ltm message-routing generic route", "/Common/@P@groute"),
    ("ltm message-routing generic peer", "/Common/@P@gpeer"),
    ("ltm message-routing generic transport-config", "/Common/bnc_transport_config"),
    ("ltm message-routing generic protocol", "/Common/@P@gprot"),
    ("ltm pool", "/Common/@P@gpool"),
]

FAMS = {
    "S5_MRET": {
        "no_pool": True,
        "ns": ["MR::equivalent_transport"],
        "event": "CLIENT_ACCEPTED",
        "profiles": "tcp {} /Common/@P@gprot {} /Common/@P@gr {}",
        "extra_rule": "when GENERICMESSAGE_INGRESS {\n if { [clientside] } {\n GENERICMESSAGE::message is_request true\n"
        " GENERICMESSAGE::message dst bnc5-backend\n }\n}\nwhen GENERICMESSAGE_EGRESS { }\n",
        "setup": [MR_SETUP],
        "objects": MR_OBJECTS,
        "client_setup": PEER_START,
        "client_teardown": PEER_STOP,
        "traffic": "python3 /var/tmp/bnc5_msg_peers.py generic-client @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    # Generated cases (no arg, /Common/dos, /Common/bnc_none, bqextra) plus a named-profile positive case in a second
    # HTTP_REQUEST handler (own log tag BNCq5DOSPOS).
    "S5_DOSL7": {
        "ns": ["DOSL7"],
        "only": ["DOSL7::enable"],
        "event": "HTTP_REQUEST",
        "profiles": "tcp {} http {} /Common/@P@dosp {}",
        "setup": [
            "security dos profile /Common/@P@dosp { application add { @P@dosapp { } } }\n",
            "security dos profile /Common/@P@dosp2 { application add { @P@dosapp2 { } } }\n",
        ],
        "objects": [
            ("security dos profile", "/Common/@P@dosp"),
            ("security dos profile", "/Common/@P@dosp2"),
        ],
        "extra_rule": "when HTTP_REQUEST priority 900 { set rc [catch { DOSL7::enable /Common/@P@dosp2 } r]; "
        'log local0. "BNCq5DOSPOS|$rc|$r|end" }\n',
        "traffic": H,
    },
}

# LINE::get via the imap/pop3 STARTTLS profiles (they need an SSL forward-proxy client-ssl + server-ssl pair with
# verified handshake). Backend: a tiny line server on the traffic host (greeting, then +OK/tagged OK per line).
LINESRV = r"""import socket, sys, threading
port, greet = int(sys.argv[1]), sys.argv[2]
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); s.bind(("0.0.0.0", port)); s.listen(8)
def one(c):
    c.sendall(greet.encode() + b"\r\n"); buf = b""
    while True:
        d = c.recv(4096)
        if not d: return
        buf += d
        while b"\n" in buf:
            l, buf = buf.split(b"\n", 1); t = l.split(b" ", 1)[0]
            c.sendall((t + b" OK done\r\n") if greet.startswith("* ") else b"+OK done\r\n")
while True:
    c, _ = s.accept(); threading.Thread(target=one, args=(c,), daemon=True).start()
"""
LINE_SSL = """ltm profile client-ssl /Common/@P@fpc {
 defaults-from /Common/clientssl
 ssl-forward-proxy enabled
 ssl-forward-proxy-verified-handshake enabled
 proxy-ca-cert /Common/default.crt
 proxy-ca-key /Common/default.key
}
ltm profile server-ssl /Common/@P@fps {
 defaults-from /Common/serverssl
 ssl-forward-proxy enabled
 ssl-forward-proxy-verified-handshake enabled
}
"""
LINE_OBJS = [
    ("ltm profile client-ssl", "/Common/@P@fpc"),
    ("ltm profile server-ssl", "/Common/@P@fps"),
]


def line_fam(prof, port, greet, lines, act="require"):
    return {
        "ns": ["LINE::get"],
        "only": ["LINE::get"],
        "event": "CLIENT_LINE",
        "profiles": f"tcp {{}} /Common/@P@fpc {{ context clientside }} /Common/@P@fps {{ context serverside }} {prof} {{}}",
        "pool": f"ltm pool /Common/@P@pool {{\n members {{ @CLIENT@:{port} {{ address @CLIENT@ }} }}\n monitor none\n}}\n",
        "setup": [LINE_SSL],
        "objects": LINE_OBJS,
        "extra_rule": 'when SERVER_LINE { set rc [catch { LINE::get } r]; log local0. "BNCq5SLINE|$rc|$r|end" }\n'
        'when CLIENT_ACCEPTED { log local0. "BNCq5SLINE|accepted|end" }\n',
        "client_setup": f"cat > /var/tmp/@P@linesrv.py <<'PY'\n{LINESRV}\nPY\n"
        f"(setsid nohup python3 /var/tmp/@P@linesrv.py {port} '{greet}' >/dev/null 2>&1 &) ; sleep 1",
        "client_teardown": "pkill -f 'python[3] /var/tmp/bnc5_linesrv'; rm -f /var/tmp/bnc5_linesrv.py",
        "traffic": f"(sleep 1; printf '{lines}'; sleep 2) | nc -w4 @VIP@ @PORT@ >/dev/null 2>&1 || true",
        "wait": 4,
    }


FAMS["S5_LINE_IMAP"] = line_fam(
    "imap", 19991, "* OK IMAP4rev1 ready", "a1 CAPABILITY\\r\\na2 NOOP\\r\\n"
)
FAMS["S5_LINE_POP3"] = line_fam("pop3", 19992, "+OK POP3 ready", "CAPA\\r\\nNOOP\\r\\n")
FAMS["S5_LINE_IMAPT"] = dict(
    FAMS["S5_LINE_IMAP"],
    traffic="(sleep 1; printf 'a1 CAPABILITY\\r\\na2 STARTTLS\\r\\n'; sleep 2) | nc -w4 @VIP@ @PORT@ "
    ">>/var/tmp/bnc5_imap.out 2>&1 || true",
)
FAMS["S5_LINE_IMAPSC"] = dict(FAMS["S5_LINE_IMAP"], event="SERVER_CONNECTED")
FAMS["S5_LINE_POP3SC"] = dict(FAMS["S5_LINE_POP3"], event="SERVER_CONNECTED")

# REWRITE::post_process in REWRITE_REQUEST_DONE: APM portal access. The APM objects (bnc5_ap access profile with
# Start -> Resource Assign (portal access bnc5_pa + portal-access webtop bnc5_wt) -> Allow, bnc5_conn connectivity
# child of /Common/connectivity) are created beforehand by hand (see report) and deleted afterwards.
FAMS["S5_REWRITE"] = {
    "ns": ["REWRITE::post_process"],
    "event": "REWRITE_REQUEST_DONE",
    "profiles": "tcp {} clientssl { context clientside } http {} /Common/@P@ap {} /Common/@P@conn {} rewrite-portal {}",
    "traffic": "rm -f /var/tmp/bnc5_cj; curl -sk -m10 -c /var/tmp/bnc5_cj -b /var/tmp/bnc5_cj -L -o /dev/null "
    "https://@VIP@:@PORT@/ ; rm -f /var/tmp/bnc5_cj",
    "wait": 3,
}

# PEM (provisioned nominal for this run). Pre-created by hand: pem policy bnc5_pol, pem profile spm bnc5_spm,
# static pem subscriber bnc5_sub (ip 192.168.9.80 = the traffic host, type private, policy bnc5_pol).
PEMPROF = "tcp {} http {} /Common/@P@spm {} /Common/classification_pem {}"
FAMS["S5_PSC"] = {
    "ns": ["PSC"],
    "event": "HTTP_REQUEST",
    "profiles": PEMPROF,
    "traffic": H,
}
FAMS["S5_PEMEN"] = {
    "ns": ["PEM::enable", "PEM::disable"],
    "event": "HTTP_REQUEST",
    "profiles": PEMPROF,
    "traffic": H,
}

# QOE: own qoe profile with video parsing on; backend = minimal MP4 server (bnc5_vidsrv.py) on the traffic host :19993.
VIDSRV = ""
if __import__("os").path.exists(__file__.replace("fams_slot5.py", "bnc5_vidsrv.py")):
    with open(__file__.replace("fams_slot5.py", "bnc5_vidsrv.py")) as source:
        VIDSRV = source.read()
QOE_BASE = {
    "ns": ["QOE"],
    "profiles": "tcp {} http {} /Common/@P@qoe {}",
    "pool": "ltm pool /Common/@P@pool {\n members { @CLIENT@:19993 { address @CLIENT@ } }\n monitor none\n}\n",
    "setup": [
        "ltm profile qoe /Common/@P@qoe { defaults-from /Common/qoe video true }\n"
    ],
    "objects": [("ltm profile qoe", "/Common/@P@qoe")],
    "extra_rule": 'when QOE_PARSE_DONE priority 900 { log local0. "BNCq5QOE|PARSE_DONE|end" }\n',
    "client_setup": "cat > /var/tmp/@P@vidsrv.py <<'PY'\n" + VIDSRV + "\nPY\n"
    "(setsid nohup python3 /var/tmp/@P@vidsrv.py 19993 >/dev/null 2>&1 &) ; sleep 1",
    "client_teardown": "pkill -f 'python[3] /var/tmp/bnc5_vidsrv'; rm -f /var/tmp/bnc5_vidsrv.py",
    "traffic": "curl -sS -m8 -o /dev/null 'http://@VIP@:@PORT@/v.mp4'",
}
FAMS["S5_QOE"] = dict(QOE_BASE, event="QOE_PARSE_DONE")
FAMS["S5_QOEH"] = dict(
    QOE_BASE,
    only=["QOE::enable", "QOE::disable"],
    event="HTTP_REQUEST",
    events={"QOE::disable": "HTTP_RESPONSE"},
)

# RADIUS::subscriber in RADIUS_AAA_* on radiusLB-subscriber-aware (PEM subscriber discovery): Accounting-Request Start
# carrying User-Name, Framed-IP, Calling-Station-Id, Acct-Session-Id and a 3GPP-IMSI VSA.
RADSEND = r"""import os, socket, struct, sys
def a(t, v): return bytes([t, 2 + len(v)]) + v
imsi = b"001010123456789"
vsa = struct.pack(">I", 10415) + bytes([1, 2 + len(imsi)]) + imsi
attrs = (a(1, b"bnc5user") + a(4, socket.inet_aton("192.168.9.80")) + a(8, socket.inet_aton("10.55.0.5"))
         + a(31, b"15551234567") + a(40, struct.pack(">I", 1)) + a(44, b"bnc5sess1") + a(26, vsa))
code = int(sys.argv[3]) if len(sys.argv) > 3 else 4
pkt = bytes([code, 9]) + struct.pack(">H", 20 + len(attrs)) + os.urandom(16) + attrs
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); s.settimeout(2); s.sendto(pkt, (sys.argv[1], int(sys.argv[2])))
try: print("REPLY", s.recv(2048).hex())
except OSError as e: print("NOREPLY", e)
"""
RAD_BASE = {
    "ns": ["RADIUS::subscriber"],
    "profiles": "udp {} /Common/radiusLB-subscriber-aware {}",
    "extra_rule": 'when RADIUS_AAA_ACCT_REQUEST priority 900 { log local0. "BNCq5RAD|ACCT_REQ|end" }\n',
    "client_setup": "cat > /var/tmp/@P@radsend.py <<'PY'\n" + RADSEND + "\nPY\n",
    "client_teardown": "rm -f /var/tmp/bnc5_radsend.py",
    "traffic": "python3 /var/tmp/@P@radsend.py @VIP@ @PORT@ >/dev/null 2>&1 || true",
}
FAMS["S5_RAD"] = dict(RAD_BASE, event="RADIUS_AAA_ACCT_REQUEST")
FAMS["S5_RADCA"] = dict(RAD_BASE, event="CLIENT_ACCEPTED")
# The PEM subscriber context (PSC::*, RADIUS::subscriber) exists in CLIENT_DATA on radiusLB-subscriber-aware (found by
# probe: CLIENT_ACCEPTED -> "PEM Subscriber Context was not initialized"/"Unable to find psc entry"; SERVER_CONNECTED ->
# "Can't apply command from this context"; RADIUS_AAA_* need an internal virtual with a pem radius-aaa profile).
FAMS["S5_RADCD"] = dict(RAD_BASE, event="CLIENT_DATA")
FAMS["S5_PSCR"] = dict(RAD_BASE, ns=["PSC"], event="CLIENT_DATA")
FAMS["S5_RADCD"]["extra_rule"] = FAMS["S5_PSCR"]["extra_rule"] = ""
FAMS["S5_PEMEN1"] = dict(FAMS["S5_PEMEN"], only=["PEM::enable"], wait=5)
FAMS["S5_PEMEN0"] = dict(
    FAMS["S5_PEMEN"], profiles="tcp {} http {}", wait=4
)  # control: no PEM profile

# AFM (provisioned nominal for this run)
FAMS["S5_IPING"] = {
    "ns": ["IP::ingress_drop_rate", "IP::ingress_rate_limit"],
    "event": "CLIENT_ACCEPTED",
    "profiles": "tcp {} http {}",
    "traffic": H,
}

# AVR (provisioned nominal for this run): own analytics profile on an HTTP virtual; S5_AVR0 = control without it.
FAMS["S5_AVR"] = {
    "ns": ["AVR::enable", "AVR::disable"],
    "event": "HTTP_REQUEST",
    "events": {"AVR::disable": "HTTP_RESPONSE"},
    "profiles": "tcp {} http {} /Common/@P@avr {}",
    "setup": [
        "ltm profile analytics /Common/@P@avr { defaults-from /Common/analytics }\n"
    ],
    "objects": [("ltm profile analytics", "/Common/@P@avr")],
    "traffic": H,
}
FAMS["S5_AVRREQ"] = dict(FAMS["S5_AVR"], events={})  # both in HTTP_REQUEST
FAMS["S5_AVRRESP"] = dict(
    FAMS["S5_AVR"], event="HTTP_RESPONSE", events={}
)  # both in HTTP_RESPONSE
FAMS["S5_AVR0"] = {
    "ns": ["AVR::enable", "AVR::disable"],
    "event": "HTTP_REQUEST",
    "profiles": "tcp {} http {}",
    "traffic": H,
}
