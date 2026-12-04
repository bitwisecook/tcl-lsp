# tcl-lsp — Copyright (C) 2026 James Deucker (bitwisecook) — SPDX: AGPL-3.0-or-later
"""Slot-3 families (SSL, ICAP/ADAPT, TDS, RTSP, BOTDEFENSE, CLASSIFY, ECA, DOSL7). Use with argspec_proto.py --fams fams_slot3."""

CSSL = (
    "ltm profile client-ssl /Common/@P@cssl { defaults-from /Common/clientssl "
    "options { dont-insert-empty-fragments } }\n"
)
OBJ_CSSL = [("ltm profile client-ssl", "/Common/@P@cssl")]
H = "curl -sS -m8 -o /dev/null 'http://@VIP@:@PORT@/a?q=1'"
with open(
    __import__("os").path.join(
        __import__("os").path.dirname(__file__), "peers_slot3.py"
    )
) as source:
    peer_source = source.read()

FAMS = {
    # HTTP-event ssl commands over a TLS1.3 handshake (curl --tlsv1.3, ALPN offered by default)
    "S3_SSL": {
        "ns": ["SSL"],
        "only": [
            "SSL::modssl_sessionid_headers",
            "SSL::nextproto",
            "SSL::tls13_secret",
        ],
        "event": "CLIENTSSL_HANDSHAKE",
        "events": {"SSL::modssl_sessionid_headers": "HTTP_REQUEST"},
        "profiles": "tcp {} /Common/@P@cssl { context clientside } http {}",
        "setup": [CSSL],
        "objects": OBJ_CSSL,
        "traffic": "curl -sk -m8 --tlsv1.3 --http1.1 -o /dev/null 'https://@VIP@:@PORT@/a?q=1'",
    },
    "S3_SSLP": {
        "ns": ["SSL"],
        "only": ["SSL::payload"],
        "event": "CLIENTSSL_DATA",
        "profiles": "tcp {} /Common/@P@cssl { context clientside }",
        "setup": [CSSL],
        "objects": OBJ_CSSL,
        "extra_rule": "when CLIENTSSL_HANDSHAKE { SSL::collect }\n",
        "traffic": "printf 'GET /a HTTP/1.0\\r\\n\\r\\n' | timeout 6 openssl s_client -quiet -connect @VIP@:@PORT@ >/dev/null 2>&1 || true",
    },
    "S3_RTSP": {
        "ns": ["RTSP"],
        "only": ["RTSP::uri"],
        "event": "RTSP_REQUEST",
        "profiles": "tcp {} rtsp {}",
        "traffic": "printf 'OPTIONS rtsp://@VIP@/a/b.html RTSP/1.0\\r\\nCSeq: 1\\r\\n\\r\\n' | nc -w3 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "S3_CLASSIFY": {
        "ns": ["CLASSIFY"],
        "event": "HTTP_REQUEST",
        "profiles": "tcp {} http {} /Common/classification_pem {}",
        "traffic": H,
    },
    "S3_ECA": {
        "ns": ["ECA"],
        "event": "HTTP_REQUEST",
        "profiles": "tcp {} http {}",
        "traffic": H,
    },
    "S3_DOSL7": {
        "ns": ["DOSL7"],
        "only": ["DOSL7::enable"],
        "event": "HTTP_REQUEST",
        "profiles": "tcp {} http {} /Common/@P@dosp {}",
        "setup": [
            "security dos profile /Common/@P@dosp { application add { @P@dosapp { } } }\n"
        ],
        "objects": [("security dos profile", "/Common/@P@dosp")],
        "traffic": H,
    },
    "S3_ECA2": {
        "ns": ["ECA"],
        "only": [
            "ECA::status",
            "ECA::username",
            "ECA::domainname",
            "ECA::client_machine_name",
        ],
        "event": "ECA_REQUEST_ALLOWED",
        "profiles": "tcp {} http {} /Common/eca {}",
        "ship_peers": False,
        "extra_rule": 'when ECA_REQUEST_DENIED { log local0. "BNCq3ECA2|ECADENIED|[ECA::status]|end" }\n'
        'when HTTP_REQUEST { log local0. "BNCq3ECA2|HTTPREQ|end" }\n',
        "client_setup": "cp /dev/null /dev/null",
        "traffic": "curl -sS -m8 -o /dev/null --ntlm -u 'bnc3dom\\\\bnc3user:dummy' 'http://@VIP@:@PORT@/a'",
    },
    "S3_BOT": {
        "ns": ["BOTDEFENSE"],
        "only": [
            "BOTDEFENSE::bot_name",
            "BOTDEFENSE::captcha_age",
            "BOTDEFENSE::captcha_status",
            "BOTDEFENSE::client_class",
            "BOTDEFENSE::client_type",
            "BOTDEFENSE::intent",
            "BOTDEFENSE::reason",
        ],
        "event": "BOTDEFENSE_ACTION",
        "profiles": "tcp {} http {} /Common/@P@bd {}",
        "setup": [
            (
                "security bot-defense profile /Common/@P@bd { defaults-from /Common/bot-defense enforcement-mode blocking "
                'class-overrides { "Malicious Bot" { mitigation { action block } } "Untrusted Bot" { mitigation { action block } } '
                '"Suspicious Browser" { mitigation { action block } } "Trusted Bot" { mitigation { action alarm } } } }\n'
            )
        ],
        "objects": [("security bot-defense profile", "/Common/@P@bd")],
        "traffic": "for ua in 'curl/7.68.0' 'sqlmap/1.5' 'python-requests/2.25' 'Googlebot/2.1 (+http://www.google.com/bot.html)'; do "
        "curl -sS -m5 -o /dev/null -A \"$ua\" 'http://@VIP@:@PORT@/a?q=1'; done",
    },
    # ICAP + ADAPT: main vs (http + request-adapt) -> internal vs (icap) -> python ICAP responder on traffic host :19950.
    # Uses argspec_proto.py post_rule/post_objects: the internal vs also carries the case rule, for ICAP_* events).
    "S3_ICAP": {
        "ns": ["ICAP"],
        "only": ["ICAP::method", "ICAP::status", "ICAP::uri"],
        "event": "ICAP_REQUEST",
        "main_rules": False,
        "events": {"ICAP::status": "ICAP_RESPONSE"},
        "profiles": "tcp {} http {} /Common/@P@radapt {} /Common/@P@sadapt {}",
        "setup": [
            "ltm pool /Common/@P@icappool { members { @CLIENT@:19950 { address @CLIENT@ } } monitor none }\n"
        ],
        "objects": [("ltm pool", "/Common/@P@icappool")],
        "post_rule": [
            "ltm virtual /Common/@P@ivs { internal profiles { /Common/icap { } /Common/tcp { } } pool /Common/@P@icappool rules { @RP@ } }\n",
            "ltm profile request-adapt /Common/@P@radapt { internal-virtual /Common/@P@ivs service-down-action ignore }\n",
            "ltm profile response-adapt /Common/@P@sadapt { internal-virtual /Common/@P@ivs service-down-action ignore }\n",
        ],
        "post_objects": [
            ("ltm profile response-adapt", "/Common/@P@sadapt"),
            ("ltm profile request-adapt", "/Common/@P@radapt"),
            ("ltm virtual", "/Common/@P@ivs"),
        ],
        "client_setup": "cat > /var/tmp/@P@peers.py <<'PEERS_EOF'\n"
        + peer_source
        + "\nPEERS_EOF\n"
        "pkill -f 'python[3] /var/tmp/bnc3_peers'; PX=/var/tmp/@P@peers; setsid nohup python3 ${PX}.py icap-server 19950 >${PX}.log 2>&1 </dev/null &\nsleep 1",
        "client_teardown": "pkill -f 'python[3] /var/tmp/bnc3_peers'; rm -f /var/tmp/@P@peers.log /var/tmp/@P@peers.py",
        "traffic": H,
    },
}
D = FAMS["S3_ICAP"]
FAMS["S3_ADAPT"] = dict(
    D,
    main_rules=True,
    ns=["ADAPT"],
    only=["ADAPT::result", "ADAPT::select", "ADAPT::service_down_action"],
    event="ADAPT_REQUEST_RESULT",
    events={
        "ADAPT::select": "ADAPT_REQUEST_HEADERS",
        "ADAPT::service_down_action": "ADAPT_REQUEST_HEADERS",
    },
    post_rule=[c.replace(" rules { @RP@ }", "") for c in D["post_rule"]],
    client_setup=D["client_setup"].replace(
        "icap-server 19950", "icap-server 19950 200"
    ),
)  # 204 without 'Allow: 204' => result 'abort'; 200 echo => 'modify'
FAMS["S3_ICAP200"] = dict(
    FAMS["S3_ICAP"],
    only=["ICAP::status"],
    event="ICAP_RESPONSE",
    client_setup=FAMS["S3_ICAP"]["client_setup"].replace(
        "icap-server 19950", "icap-server 19950 200"
    ),
)
FAMS["S3_TDS"] = {
    "ns": ["TDS"],
    "event": "TDS_REQUEST",
    "events": {},
    "profiles": "tcp {}",
    "ship_peers": False,
    "traffic": "python3 /var/tmp/bnc3_peers.py tds-prelogin @VIP@ @PORT@ >/dev/null 2>&1 || true",
}
FAMS["S3_ADBG"] = dict(FAMS["S3_ADAPT"], only=["ADAPT::result"], wait=6)
FAMS["S3_NPN"] = dict(
    FAMS["S3_SSL"],
    only=["SSL::nextproto"],
    event="CLIENTSSL_CLIENTHELLO",
    events={},
    traffic="curl -sk -m8 --tlsv1.2 --http1.1 -o /dev/null 'https://@VIP@:@PORT@/a?q=1'; printf '' | timeout 5 openssl s_client -connect @VIP@:@PORT@ -alpn h2,http/1.1 -nextprotoneg http/1.1 >/dev/null 2>&1 || true",
)
FAMS["S3_ECB"] = {
    "ns": ["ECA"],
    "only": ["ECA::status"],
    "event": "ECA_REQUEST_ALLOWED",
    "profiles": "tcp {} http {} /Common/oneconnect {} /Common/ntlm {} /Common/eca {}",
    "extra_rule": 'when ECA_REQUEST_DENIED { log local0. "BNCq3ECBX|DENIED|[ECA::status]" }\nwhen HTTP_REQUEST { log local0. "BNCq3ECBX|HTTPREQ" }\n',
    "traffic": "python3 /var/tmp/bnc3_peers.py ntlm-negotiate @VIP@ @PORT@; curl -sS -m6 -o /dev/null --ntlm -u 'D\\\\u:dummy' 'http://@VIP@:@PORT@/a'",
}
FAMS["S3X_ECA"] = {
    "ns": ["ECA"],
    "only": [
        "ECA::status",
        "ECA::username",
        "ECA::domainname",
        "ECA::client_machine_name",
    ],
    "event": "HTTP_REQUEST",
    "profiles": "tcp {} http {} /Common/oneconnect {} /Common/ntlm {} /Common/eca {}",
    "extra_rule": 'when ECA_REQUEST_ALLOWED { log local0. "BNCq3ECAX|ALLOWED" }\nwhen ECA_REQUEST_DENIED { log local0. "BNCq3ECAX|DENIED" }\n',
    "traffic": "python3 /var/tmp/bnc3_peers.py ntlm-negotiate @VIP@ @PORT@ >/dev/null 2>&1 || true",
}
