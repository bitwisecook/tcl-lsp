"""Slot-1 protocol families (HTTP feature plugins)."""

from argspec_proto import http_traffic

with open("proto_peers_slot1.py") as source:
    peer_source = source.read()

PEER = {
    "pool": "ltm pool /Common/@P@pool {\n members { @CLIENT@:19961 { address @CLIENT@ } }\n monitor none\n}\n",
    "ship_peers": False,
    "client_setup": "cat > /var/tmp/bnc1_peer.py <<'PY'\n"
    + peer_source
    + "\nPY\nsetsid nohup python3 /var/tmp/bnc1_peer.py server 19961 </dev/null >/dev/null 2>&1 &\nsleep 1",
    "client_teardown": "pkill -f 'bnc1_peer[.]py server'; rm -f /var/tmp/bnc1_peer.py",
}

FAMS = {
    "S1_CACHE": {
        "ns": ["CACHE"],
        "only": [
            "CACHE::age",
            "CACHE::disable",
            "CACHE::disabled",
            "CACHE::enable",
            "CACHE::expire",
            "CACHE::fresh",
            "CACHE::hits",
        ],
        "event": "CACHE_REQUEST",
        "profiles": "tcp {} http {} /Common/webacceleration {}",
        "traffic": http_traffic(),
    },
    "S1_AM": {
        "ns": ["AM"],
        "event": "AM_REQUEST",
        "events": {
            "AM::age": "AM_CACHE_RESPONSE",
            "AM::media_playlist": "AM_MEDIA_PLAYLIST",
            "AM::policy_node": "AM_CACHE_UPDATE",
        },
        "profiles": "tcp {} http {} /Common/webacceleration {}",
        "traffic": http_traffic(),
    },
    "S1_STREAM": dict(
        ns=["STREAM"],
        only=["STREAM::disable", "STREAM::enable", "STREAM::match", "STREAM::replace"],
        event="HTTP_RESPONSE",
        events={"STREAM::match": "STREAM_MATCHED", "STREAM::replace": "STREAM_MATCHED"},
        profiles="tcp {} http {} /Common/@P@strm {}",
        setup=[
            "ltm profile stream /Common/@P@strm { defaults-from /Common/stream source abc target xyz }\n"
        ],
        objects=[("ltm profile stream", "/Common/@P@strm")],
        extra_rule="when HTTP_REQUEST { HTTP::header remove Accept-Encoding }\n",
        traffic=http_traffic("/html"),
        **PEER,
    ),
    "S1_HTML": dict(
        ns=["HTML"],
        only=["HTML::comment"],
        event="HTML_COMMENT_MATCHED",
        profiles="tcp {} http {} /Common/@P@html {}",
        setup=[
            "ltm html-rule comment-raise-event /Common/@P@hrc { }\n",
            "ltm profile html /Common/@P@html { defaults-from /Common/html rules { /Common/@P@hrc } }\n",
        ],
        objects=[
            ("ltm profile html", "/Common/@P@html"),
            ("ltm html-rule comment-raise-event", "@P@hrc"),
        ],
        extra_rule="when HTTP_REQUEST { HTTP::header remove Accept-Encoding }\nwhen HTTP_RESPONSE { HTML::enable }\n",
        traffic=http_traffic("/html"),
        **PEER,
    ),
    "S1_REWRITE": {
        "ns": ["REWRITE"],
        "only": ["REWRITE::post_process"],
        "event": "REWRITE_REQUEST_DONE",
        "profiles": "tcp {} http {} /Common/rewrite-uri-translation {}",
        "traffic": http_traffic(),
    },
    "S1_REJECT": {
        "ns": ["HTTP::reject_reason"],
        "event": "HTTP_REJECT",
        "profiles": "tcp {} http {}",
        "traffic": "printf 'GET / HTTP/1.1\\r\\nHost: x\\r\\nBad Header Line\\r\\n\\r\\n' | nc -w3 @VIP@ @PORT@ >/dev/null 2>&1 || true",
    },
    "S1_HTTPLOG": {
        "ns": ["HTTPLOG"],
        "event": "HTTP_REQUEST",
        "profiles": "tcp {} http {} /Common/request-log {}",
        "traffic": http_traffic(),
    },
    # DEMANGLE is the APM Portal Access URI-demangling hudfilter (modules/hudfilter/demangle); it is in the chain only
    # with a portal-mode rewrite profile, which needs TCP, HTTP, Access and Connectivity profiles. The access profile
    # is the owner's allow-only profile, referenced read-only.
    "S1_DEMANGLE": {
        "ns": ["DEMANGLE"],
        "event": "HTTP_REQUEST",
        "profiles": "tcp {} clientssl { context clientside } http {} /Common/__tcl_lsp_evtflow_efd_apm_allow {} "
        "/Common/@P@conn {} rewrite-portal {}",
        "setup": [
            "apm profile connectivity /Common/@P@conn {\n defaults-from /Common/connectivity\n}\n"
        ],
        "objects": [("apm profile connectivity", "/Common/@P@conn")],
        "traffic": "rm -f /tmp/@P@cj; curl -sk -m10 -L -c /tmp/@P@cj -b /tmp/@P@cj -o /dev/null 'https://@VIP@:@PORT@/a'; rm -f /tmp/@P@cj",
    },
    "S1_WS": dict(
        ns=["WS::disconnect"],
        event="WS_CLIENT_FRAME_DONE",
        events={},
        profiles="tcp {} http {} /Common/websocket {}",
        traffic="python3 /var/tmp/bnc1_peer.py wsclient @VIP@ @PORT@",
        **PEER,
    ),
}


# --- S1G_* : plugin enable/disable families run with the profile that puts the plugin's filter in the chain ---
BIG_SRV = """
import http.server, socketserver, sys
BODY = ("<html><body>" + "<p>lorem ipsum dolor sit amet <a href=\\"/x\\">link</a></p>\\n" * 120 + "</body></html>").encode()
class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def _r(self):
        n = int(self.headers.get("Content-Length") or 0)
        if n: self.rfile.read(n)
        ct = "text/xml" if self.path.startswith("/xml") else "text/html"
        self.send_response(200); self.send_header("Content-Type", ct)
        self.send_header("Cache-Control", "max-age=300")
        self.send_header("Content-Length", str(len(BODY))); self.end_headers(); self.wfile.write(BODY)
    do_GET = do_POST = _r
    def log_message(self, *a): pass
socketserver.ThreadingTCPServer.allow_reuse_address = True
socketserver.ThreadingTCPServer(("0.0.0.0", 19962), H).serve_forever()
"""
BIG = {
    "pool": "ltm pool /Common/@P@pool {\n members { @CLIENT@:19962 { address @CLIENT@ } }\n monitor none\n}\n",
    "client_setup": "cat > /var/tmp/bnc1_big.py <<'PY'"
    + BIG_SRV
    + "PY\nsetsid nohup python3 /var/tmp/bnc1_big.py </dev/null >/dev/null 2>&1 &\nsleep 1",
    "client_teardown": "pkill -f 'python[3] /var/tmp/bnc1_big'; rm -f /var/tmp/bnc1_big.py",
}
NOAE = "when HTTP_REQUEST { HTTP::header remove Accept-Encoding }\n"
GZ = "-H 'Accept-Encoding: gzip'"

FAMS.update(
    {
        "S1G_HTML": dict(
            ns=["HTML"],
            only=["HTML::enable", "HTML::disable"],
            event="HTTP_RESPONSE",
            profiles="tcp {} http {} /Common/html {}",
            extra_rule=NOAE,
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_REWRITE": dict(
            ns=["REWRITE"],
            only=["REWRITE::enable", "REWRITE::disable"],
            event="HTTP_REQUEST",
            events={"REWRITE::disable": "HTTP_RESPONSE"},
            profiles="tcp {} http {} /Common/rewrite-uri-translation {}",
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_XML": dict(
            ns=["XML"],
            only=["XML::enable", "XML::disable"],
            event="HTTP_REQUEST",
            profiles="tcp {} http {} /Common/xml {}",
            traffic="curl -sS -m8 -o /dev/null -H 'Content-Type: text/xml' -d '<a><b>1</b></a>' 'http://@VIP@:@PORT@/xml'",
            **BIG,
        ),
        "S1G_NTLM": dict(
            ns=["NTLM"],
            only=["NTLM::enable", "NTLM::disable"],
            event="HTTP_REQUEST",
            profiles="tcp {} http {} /Common/ntlm {} /Common/oneconnect {}",
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_CLASSIFICATION": dict(
            ns=["CLASSIFICATION"],
            only=["CLASSIFICATION::enable", "CLASSIFICATION::disable"],
            event="CLIENT_ACCEPTED",
            events={},
            profiles="tcp {} http {} /Common/classification {}",
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_CLASSIFICATION_H": dict(
            ns=["CLASSIFICATION"],
            only=["CLASSIFICATION::enable", "CLASSIFICATION::disable"],
            event="HTTP_REQUEST",
            profiles="tcp {} http {} /Common/classification {}",
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_COMPRESS": dict(
            ns=["COMPRESS"],
            only=["COMPRESS::enable", "COMPRESS::disable"],
            event="HTTP_RESPONSE",
            profiles="tcp {} http {} /Common/httpcompression {}",
            traffic=http_traffic("/html", extra=GZ),
            **BIG,
        ),
        "S1G_STREAM": dict(
            ns=["STREAM"],
            only=["STREAM::expression"],
            event="HTTP_RESPONSE",
            profiles="tcp {} http {} /Common/@P@strm {}",
            setup=[
                "ltm profile stream /Common/@P@strm { defaults-from /Common/stream source abc target xyz }\n"
            ],
            objects=[("ltm profile stream", "/Common/@P@strm")],
            extra_rule=NOAE,
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_STREAM_Q": dict(
            ns=["STREAM"],
            only=["STREAM::expression"],
            event="HTTP_REQUEST",
            profiles="tcp {} http {} /Common/@P@strm {}",
            setup=[
                "ltm profile stream /Common/@P@strm { defaults-from /Common/stream source abc target xyz }\n"
            ],
            objects=[("ltm profile stream", "/Common/@P@strm")],
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_CACHE_RQ": dict(
            ns=["CACHE"],
            only=[
                "CACHE::accept_encoding",
                "CACHE::priority",
                "CACHE::statskey",
                "CACHE::uri",
                "CACHE::useragent",
                "CACHE::userkey",
            ],
            event="CACHE_REQUEST",
            profiles="tcp {} http {} /Common/webacceleration {}",
            traffic=http_traffic("/html") + "; sleep 1; " + http_traffic("/html"),
            **BIG,
        ),
        "S1G_CACHE_RS": dict(
            ns=["CACHE"],
            only=[
                "CACHE::accept_encoding",
                "CACHE::priority",
                "CACHE::statskey",
                "CACHE::uri",
                "CACHE::useragent",
                "CACHE::userkey",
            ],
            event="CACHE_RESPONSE",
            profiles="tcp {} http {} /Common/webacceleration {}",
            traffic=http_traffic("/html") + "; sleep 1; " + http_traffic("/html"),
            **BIG,
        ),
        "S1G_CACHE_H": dict(
            ns=["CACHE"],
            only=[
                "CACHE::accept_encoding",
                "CACHE::priority",
                "CACHE::statskey",
                "CACHE::uri",
                "CACHE::useragent",
                "CACHE::userkey",
            ],
            event="HTTP_REQUEST",
            profiles="tcp {} http {} /Common/webacceleration {}",
            traffic=http_traffic("/html") + "; sleep 1; " + http_traffic("/html"),
            **BIG,
        ),
        "S1G_HTTPURI": {
            "ns": ["HTTP::uri"],
            "only": ["HTTP::uri"],
            "event": "HTTP_REQUEST",
            "profiles": "tcp {} http {}",
            "traffic": http_traffic("/a?q=1"),
        },
        "S1G_REWRITE2": dict(
            ns=["REWRITE"],
            only=["REWRITE::enable", "REWRITE::disable"],
            event="HTTP_REQUEST",
            events={"REWRITE::disable": "HTTP_RESPONSE"},
            profiles="tcp {} http {} /Common/@P@rw {}",
            setup=[
                (
                    "ltm profile rewrite /Common/@P@rw { defaults-from /Common/rewrite-uri-translation rewrite-mode uri-translation "
                    "uri-rules { r1 { type both client { scheme http host @VIP@ port @PORT@ path / } "
                    "server { scheme http host @CLIENT@ port 19962 path / } } } }\n"
                )
            ],
            objects=[("ltm profile rewrite", "/Common/@P@rw")],
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_REWRITE3": {
            "ns": ["REWRITE"],
            "only": ["REWRITE::enable", "REWRITE::disable"],
            "event": "HTTP_REQUEST",
            "events": {"REWRITE::disable": "HTTP_RESPONSE"},
            "profiles": "tcp {} clientssl { context clientside } http {} /Common/__tcl_lsp_evtflow_efd_apm_allow {} "
            "/Common/@P@conn {} rewrite-portal {}",
            "setup": [
                "apm profile connectivity /Common/@P@conn {\n defaults-from /Common/connectivity\n}\n"
            ],
            "objects": [("apm profile connectivity", "/Common/@P@conn")],
            "traffic": "rm -f /tmp/@P@cj; curl -sk -m10 -L -c /tmp/@P@cj -b /tmp/@P@cj -o /dev/null 'https://@VIP@:@PORT@/a'; rm -f /tmp/@P@cj",
        },
        "S1G_VDI": {
            "ns": ["VDI"],
            "only": ["VDI::enable", "VDI::disable"],
            "event": "HTTP_REQUEST",
            "profiles": "tcp {} clientssl { context clientside } http {} /Common/__tcl_lsp_evtflow_efd_apm_allow {} "
            "/Common/@P@conn {} /Common/@P@vdi {}",
            "setup": [
                "apm profile connectivity /Common/@P@conn {\n defaults-from /Common/connectivity\n}\n",
                "apm profile vdi /Common/@P@vdi { defaults-from /Common/vdi }\n",
            ],
            "objects": [
                ("apm profile vdi", "/Common/@P@vdi"),
                ("apm profile connectivity", "/Common/@P@conn"),
            ],
            "traffic": "rm -f /tmp/@P@cj; curl -sk -m10 -L -c /tmp/@P@cj -b /tmp/@P@cj -o /dev/null 'https://@VIP@:@PORT@/a'; rm -f /tmp/@P@cj",
        },
        "S1G_PSM_FTP": {
            "ns": ["PSM::FTP"],
            "event": "CLIENT_ACCEPTED",
            "profiles": "tcp {} /Common/@P@ftp {}",
            "setup": [
                "ltm profile ftp /Common/@P@ftp { defaults-from /Common/ftp security enabled }\n"
            ],
            "objects": [("ltm profile ftp", "/Common/@P@ftp")],
            "traffic": "nc -w2 @VIP@ @PORT@ </dev/null >/dev/null 2>&1 || true",
        },
        "S1G_PSM_SMTP": {
            "ns": ["PSM::SMTP"],
            "event": "CLIENT_ACCEPTED",
            "profiles": "tcp {} /Common/@P@smtp {}",
            "setup": [
                "ltm profile smtp /Common/@P@smtp { defaults-from /Common/smtp security enabled }\n"
            ],
            "objects": [("ltm profile smtp", "/Common/@P@smtp")],
            "traffic": "nc -w2 @VIP@ @PORT@ </dev/null >/dev/null 2>&1 || true",
        },
        "S1G_PSM_HTTP": dict(
            ns=["PSM::HTTP"],
            event="HTTP_REQUEST",
            profiles="tcp {} http {}",
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_POP3": {
            "ns": ["POP3"],
            "only": ["POP3::enable", "POP3::disable"],
            "event": "CLIENT_ACCEPTED",
            "profiles": "tcp {} /Common/@P@pop3 {}",
            "setup": [
                "ltm profile pop3 /Common/@P@pop3 { defaults-from /Common/pop3 activation-mode allow }\n"
            ],
            "objects": [("ltm profile pop3", "/Common/@P@pop3")],
            "traffic": "nc -w2 @VIP@ @PORT@ </dev/null >/dev/null 2>&1 || true",
        },
        "S1G_POP3_REQ": {
            "ns": ["POP3"],
            "only": ["POP3::enable", "POP3::disable"],
            "event": "CLIENT_ACCEPTED",
            "profiles": "tcp {} /Common/pop3 {}",
            "traffic": "nc -w2 @VIP@ @PORT@ </dev/null >/dev/null 2>&1 || true",
        },
        "S1G_CLASS_TCP": {
            "ns": ["CLASSIFICATION"],
            "only": ["CLASSIFICATION::enable", "CLASSIFICATION::disable"],
            "event": "CLIENT_ACCEPTED",
            "profiles": "tcp {} /Common/classification {}",
            "traffic": "nc -w2 @VIP@ @PORT@ </dev/null >/dev/null 2>&1 || true",
        },
        "S1G_CLASS_PEM": dict(
            ns=["CLASSIFICATION"],
            only=["CLASSIFICATION::enable", "CLASSIFICATION::disable"],
            event="CLIENT_ACCEPTED",
            profiles="tcp {} http {} /Common/classification_pem {}",
            traffic=http_traffic("/html"),
            **BIG,
        ),
        "S1G_POP3_SSL": {
            "ns": ["POP3"],
            "only": ["POP3::enable", "POP3::disable"],
            "event": "CLIENT_ACCEPTED",
            "profiles": "tcp {} /Common/@P@pop3 {} clientssl { context clientside }",
            "setup": [
                "ltm profile pop3 /Common/@P@pop3 { defaults-from /Common/pop3 activation-mode allow }\n"
            ],
            "objects": [("ltm profile pop3", "/Common/@P@pop3")],
            "traffic": "nc -w2 @VIP@ @PORT@ </dev/null >/dev/null 2>&1 || true",
        },
        "S1G_POP3_FP": {
            "ns": ["POP3"],
            "only": ["POP3::enable", "POP3::disable"],
            "event": "CLIENT_ACCEPTED",
            "profiles": "tcp {} /Common/@P@pop3 {} /Common/@P@cs { context clientside } /Common/@P@ss { context serverside }",
            "setup": [
                "ltm profile pop3 /Common/@P@pop3 { defaults-from /Common/pop3 activation-mode allow }\n",
                (
                    "ltm profile client-ssl /Common/@P@cs { defaults-from /Common/clientssl cert-key-chain { default { cert /Common/default.crt key /Common/default.key } } "
                    "ssl-forward-proxy enabled ssl-forward-proxy-verified-handshake enabled proxy-ca-cert /Common/default.crt proxy-ca-key /Common/default.key }\n"
                ),
                "ltm profile server-ssl /Common/@P@ss { defaults-from /Common/serverssl ssl-forward-proxy enabled ssl-forward-proxy-verified-handshake enabled }\n",
            ],
            "objects": [
                ("ltm profile pop3", "/Common/@P@pop3"),
                ("ltm profile client-ssl", "/Common/@P@cs"),
                ("ltm profile server-ssl", "/Common/@P@ss"),
            ],
            "traffic": "nc -w2 @VIP@ @PORT@ </dev/null >/dev/null 2>&1 || true",
        },
    }
)
