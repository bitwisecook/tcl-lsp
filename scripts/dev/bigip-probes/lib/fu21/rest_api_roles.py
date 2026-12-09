# SPDX-License-Identifier: AGPL-3.0-or-later
"""iControl REST access by role: attach, legacy timing, rule profiler, flow data.

For each BIG-IP role in ROLES a disposable local user is created (root, over
ssh), and that user then drives every step through iControl REST only:

  auth   password self-change (admin-set passwords start expired), basic auth,
         token login (/mgmt/shared/authn/login)
  step1  fetch the rule and the virtual server, attach the rule by PATCHing the
         virtual's ordered `rules` list, read the list back, restore it
  step2  reset-stats, rule stats before, N requests, rule stats after
  step3  rule-profiler create, read, start, read log during capture, stop,
         read log after stop, delete; if create is refused, root creates the
         profiler and the role tries start/stop/delete on it
  step4  connection table for the virtual with a flow held open on both legs,
         and /mgmt/tm/util/bash running a bounded tcpdump

Root (ssh/tmsh) only sets up, checks the state between roles and tears down.
Passwords and tokens never reach the transcript; tokens appear as
`<token:ROLE>`. Usernames must start with an alphanumeric character
(01070595:3), so the users are `tclprobefu21_<code>` instead of carrying the
probe prefix; they are collision-checked, deleted and proven absent like every
other probe object.
"""

from __future__ import annotations

import datetime as dt
import http.client
import http.server
import json
import re
import secrets
import socket
import ssl
import sys
import threading
import time
import urllib.error
import urllib.request

from lab import PREFIX, Run, ssh, write_conf

MGMT = "https://192.168.9.24:8443"
VIP = ("192.168.9.24", 19960)
BACKEND_PORT = 19990
CASE = "API-roles"
N = PREFIX + "api_"
RULE0, RULE = f"{N}r0", f"{N}rule"
VS, POOL = f"{N}vs", f"{N}pool"
USER_PREFIX = "tclprobefu21_"
REQUESTS = 10
ROLES = [
    ("adm", "admin"),
    ("radm", "resource-admin"),
    ("mgr", "manager"),
    ("aped", "application-editor"),
    ("irm", "irule-manager"),
    ("opr", "operator"),
    ("logm", "log-manager"),
    ("aud", "auditor"),
    ("gst", "guest"),
    ("noac", "no-access"),
]
CTX = ssl.create_default_context()
CTX.check_hostname = False
CTX.verify_mode = ssl.CERT_NONE


def tilde(path: str) -> str:
    return path.replace("/", "~")


# backend and client ---------------------------------------------------------------
class Echo(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        body = f"backend {self.path}\n".encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_a):
        pass

    def handle(self):
        # BIG-IP resets idle server-side connections; that is not an error here.
        try:
            super().handle()
        except ConnectionResetError:
            pass


def get(path: str) -> tuple[int, int]:
    c = http.client.HTTPConnection(*VIP, timeout=10)
    c.connect()
    port = c.sock.getsockname()[1]
    c.request("GET", path, headers={"Connection": "close"})
    resp = c.getresponse()
    resp.read()
    c.close()
    return resp.status, port


# REST with redaction ----------------------------------------------------------
class Rest:
    def __init__(self, run: Run, user: str, code: str):
        self.run, self.user, self.code = run, user, code
        self.password = ""
        self.token = ""
        self.secrets: dict[str, str] = {}

    def red(self, text: str) -> str:
        for s, label in self.secrets.items():
            if s:
                text = text.replace(s, label)
        # a token is printed in the login response before it is known here
        return re.sub(
            r'("token": ?")[A-Za-z0-9]{8,}(")', r"\1<token:" + self.code + r">\2", text
        )

    def call(
        self,
        method: str,
        path: str,
        body=None,
        auth: str = "token",
        show: int = 4000,
        note: str = "",
        learn_token: bool = False,
    ) -> tuple[int, dict | str]:
        headers = {"Content-Type": "application/json"}
        if auth == "token" and self.token:
            headers["X-F5-Auth-Token"] = self.token
        elif auth in ("basic", "token"):
            import base64

            headers["Authorization"] = (
                "Basic "
                + base64.b64encode(f"{self.user}:{self.password}".encode()).decode()
            )
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(
            MGMT + path, data=data, method=method, headers=headers
        )
        t0 = time.time()
        try:
            with urllib.request.urlopen(req, context=CTX, timeout=60) as r:
                st, raw, hdrs = r.status, r.read().decode("utf-8", "replace"), r.headers
        except urllib.error.HTTPError as e:
            st, raw, hdrs = e.code, e.read().decode("utf-8", "replace"), e.headers
        ms = (time.time() - t0) * 1000
        try:
            parsed: dict | str = json.loads(raw)
        except ValueError:
            parsed = raw
        if learn_token and st == 200 and isinstance(parsed, dict):
            self.token = parsed.get("token", {}).get("token", "")
            if self.token:
                self.secrets[self.token] = f"<token:{self.code}>"
        w = self.run.w
        w(
            f"> {method} {self.red(path)}  [auth={'X-F5-Auth-Token <token:' + self.code + '>' if 'X-F5-Auth-Token' in headers else ('basic ' + self.user + ':<password>' if 'Authorization' in headers else 'none')}]"
            + (f"  ({note})" if note else "")
        )
        if body is not None:
            w("  request: " + self.red(json.dumps(body)))
        corr = {
            k: v
            for k, v in hdrs.items()
            if k.lower().startswith(("x-", "rest")) and "token" not in k.lower()
        }
        w(f"< {st}  ({ms:.0f} ms)" + (f"  headers: {json.dumps(corr)}" if corr else ""))
        text = self.red(json.dumps(parsed) if isinstance(parsed, dict) else parsed)
        if st >= 300:
            show = max(show, 2000)
        if len(text) > show:
            text = text[:show] + f" …[{len(text) - show} more chars]"
        self.run.block(text)
        return st, parsed


def log_lines(parsed) -> list[str]:
    if isinstance(parsed, dict):
        return parsed.get("apiRawValues", {}).get("apiAnonymous", "").splitlines()
    return []


def utc_now(back: float = 0) -> str:
    return (dt.datetime.now(dt.timezone.utc) - dt.timedelta(seconds=back)).strftime(
        "%Y-%m-%dT%H:%M:%SZ"
    )


# setup -------------------------------------------------------------------------
def setup(run: Run) -> None:
    run.section("setup (root over ssh/tmsh)")
    objs = [
        (
            "ltm pool",
            POOL,
            f"ltm pool /Common/{POOL} {{\n    members {{ 192.168.9.80:{BACKEND_PORT} {{ address 192.168.9.80 }} }}\n}}\n",
        ),
        (
            "ltm rule",
            RULE0,
            f"ltm rule /Common/{RULE0} {{\nwhen HTTP_REQUEST {{\n    HTTP::header insert X-Lab-R0 1\n}}\n}}\n",
        ),
        (
            "ltm rule",
            RULE,
            f"ltm rule /Common/{RULE} {{\ntiming on\nwhen HTTP_REQUEST {{\n    set p [HTTP::path]\n}}\n}}\n",
        ),
        (
            "ltm virtual",
            VS,
            (
                f"ltm virtual /Common/{VS} {{\n    destination {VIP[0]}:{VIP[1]}\n    ip-protocol tcp\n"
                f"    mask 255.255.255.255\n    pool /Common/{POOL}\n    profiles {{ /Common/tcp {{ }} /Common/http {{ }} }}\n"
                f"    rules {{ /Common/{RULE0} }}\n    source 0.0.0.0/0\n    source-address-translation {{ type automap }}\n}}\n"
            ),
        ),
    ]
    for kind, name, text in objs:
        ok, _ = run.merge(kind, name, write_conf(CASE, f"{name}.conf", text))
        if not ok:
            raise SystemExit(f"{name} rejected")
    run.extra_cleanup.append(
        (
            "stop and delete any probe rule-profiler left by a role",
            (
                f"for p in $(tmsh list ltm rule-profiler one-line 2>/dev/null | grep -o '{N}rp_[a-z_]*'); do "
                f"tmsh stop ltm rule-profiler $p; tmsh delete ltm rule-profiler $p; done; "
                f"tmsh list ltm rule-profiler one-line 2>/dev/null | grep -c {N}rp_"
            ),
        )
    )


def make_user(run: Run, code: str, role: str) -> Rest:
    user = USER_PREFIX + code
    if run.exists("auth user", user):
        run.w(f"ABORT: auth user {user} already exists")
        raise SystemExit(2)
    run.w(f"absent before create: auth user {user} (ok)")
    pw = "Fu21-" + secrets.token_urlsafe(18)
    rc, out = ssh(
        f"tmsh create auth user {user} password '{pw}' "
        f"partition-access add {{ all-partitions {{ role {role} }} }} shell none"
    )
    run.w(
        f"$ tmsh create auth user {user} password '<password>' partition-access add "
        f"{{ all-partitions {{ role {role} }} }} shell none"
    )
    run.block(out.replace(pw, "<password>") or "(no output)")
    run.w(f"  [rc={rc}]")
    if run.exists("auth user", user):
        run.owned.append(("auth user", user))
    r = Rest(run, user, code)
    r.password = pw
    r.secrets[pw] = "<password>"
    return r


def rules_now(run: Run) -> str:
    _, out = ssh(f"tmsh list ltm virtual {VS} rules")
    return " ".join(out.split())


def root_reset_rules(run: Run, want: list[str]) -> None:
    run.modify(f"tmsh modify ltm virtual {VS} rules {{ {' '.join(want)} }}")


# per-role steps ------------------------------------------------------------------
def auth(r: Rest) -> None:
    run = r.run
    run.section(f"[{r.code}] auth")
    r.call(
        "GET",
        "/mgmt/tm/sys/version",
        auth="basic",
        note="admin-set password, before self-change",
    )
    new = "Fu21-" + secrets.token_urlsafe(18)
    r.secrets[new] = "<password2>"
    st, _ = r.call(
        "PATCH",
        f"/mgmt/shared/authz/users/{r.user}",
        {"oldPassword": r.password, "password": new},
        auth="basic",
        note="self-service password change",
    )
    if st == 200:
        r.password = new
    r.call("GET", "/mgmt/tm/sys/version", auth="basic")
    st, _p = r.call(
        "POST",
        "/mgmt/shared/authn/login",
        {"username": r.user, "password": r.password, "loginProviderName": "tmos"},
        auth="none",
        learn_token=True,
    )
    if r.token:
        r.call("GET", "/mgmt/tm/sys/version", note="token auth")


def step1(r: Rest) -> None:
    run = r.run
    run.section(f"[{r.code}] step 1: fetch and attach")
    rp, vp = (
        f"/mgmt/tm/ltm/rule/{tilde('/Common/' + RULE)}",
        f"/mgmt/tm/ltm/virtual/{tilde('/Common/' + VS)}",
    )
    r.call("GET", rp)
    r.call("GET", vp)
    st, p = r.call(
        "GET", vp + "?$select=rules,fullPath", note="original ordered attachment list"
    )
    orig = (
        p.get("rules", [])
        if st == 200 and isinstance(p, dict)
        else [f"/Common/{RULE0}"]
    )
    st, _ = r.call(
        "PATCH", vp, {"rules": orig + [f"/Common/{RULE}"]}, note="attach as last"
    )
    r.call("GET", vp + "?$select=rules", note="read back")
    if st == 200:
        r.call("PATCH", vp, {"rules": orig}, note="restore original list")
        r.call("GET", vp + "?$select=rules", note="read back after restore")
    now = rules_now(run)
    run.w(f"root check: {now}")
    if f"{RULE} " in now + " " or RULE0 not in now:
        run.w("root: list not restored by the role; restoring")
        root_reset_rules(run, [RULE0])


def step2(r: Rest) -> None:
    run = r.run
    run.section(f"[{r.code}] step 2: legacy timing (rule-level `timing on`)")
    run.w(
        f"root: attach {RULE} after {RULE0} so the timed rule runs (step 2 and 3 need traffic through it)"
    )
    root_reset_rules(run, [RULE0, RULE])
    r.call(
        "POST",
        "/mgmt/tm/ltm/rule",
        {"command": "reset-stats", "name": f"/Common/{RULE}"},
    )
    sp = f"/mgmt/tm/ltm/rule/{tilde('/Common/' + RULE)}/stats"
    r.call("GET", sp, note="before")
    sts = [get(f"/fu21/api/{r.code}/t{i}")[0] for i in range(REQUESTS)]
    run.w(
        f"client: {REQUESTS} requests, one TCP connection each, GET /fu21/api/{r.code}/t<i>; statuses {sts}"
    )
    time.sleep(1)
    r.call("GET", sp, note=f"after {REQUESTS} requests")
    r.call("GET", sp + "?options=raw", note="raw option")


def step3(r: Rest) -> None:
    run = r.run
    run.section(f"[{r.code}] step 3: bounded rule-profiler capture")
    name = f"/Common/{N}rp_{r.code}"
    pp = f"/mgmt/tm/ltm/rule-profiler/{tilde(name)}"
    body = {
        "name": name.split("/")[-1],
        "partition": "Common",
        "vsFilter": [f"/Common/{VS}"],
        "ruleFilter": [f"/Common/{RULE}"],
        "eventFilter": ["HTTP_REQUEST"],
        "occMask": ["event", "rule", "rule-vm", "cmd-vm", "cmd", "var-mod", "bytecode"],
        "period": 600000,
        "publisher": "/Common/local-syslog-publisher",
        "state": "enabled",
    }
    st, _ = r.call("POST", "/mgmt/tm/ltm/rule-profiler", body, note="configure")
    if st != 200:
        name = f"/Common/{N}rp_{r.code}_root"
        pp = f"/mgmt/tm/ltm/rule-profiler/{tilde(name)}"
        run.w(
            f"root: create refused for the role; root creates {name} so start/stop/delete can be tried"
        )
        if run.exists("ltm rule-profiler", name.split("/")[-1]):
            raise SystemExit("profiler collision")
        run.tmsh(
            f"tmsh create ltm rule-profiler {name} vs-filter add {{ /Common/{VS} }} rule-filter add "
            f"{{ /Common/{RULE} }} event-filter add {{ HTTP_REQUEST }} occ-mask {{ event rule rule-vm "
            f"cmd-vm cmd var-mod bytecode }} period 600000 publisher /Common/local-syslog-publisher state enabled"
        )
    r.call("GET", pp, note="status: configuration")
    r.call("GET", pp + "/stats", note="status: stats")
    t0 = utc_now(2)
    st_start, _ = r.call(
        "POST",
        "/mgmt/tm/ltm/rule-profiler",
        {"command": "start", "name": name},
        note="start",
    )
    time.sleep(1)
    got = [get(f"/fu21/api/{r.code}/p{i}") for i in range(2)]
    ports = {str(p) for _, p in got}
    run.w(
        f"client: 2 requests GET /fu21/api/{r.code}/p<i>; (status, client port) {got}"
    )
    t_req = time.time()

    def poll(phase: str, limit: float) -> int:
        t1 = time.time()
        while True:
            st, p = r.call(
                "GET",
                f"/mgmt/tm/sys/log/ltm/stats?options=range,{t0}",
                show=0,
                note=f"retrieve: {phase}; matching lines printed below",
            )
            lines = log_lines(p)
            rp = [
                l
                for l in lines
                if "RP_" in l and VS in l and any(f",{q}," in l for q in ports)
            ]
            notes = [l for l in lines if "profiler" in l.lower()]
            run.w(
                f"  {len(lines)} log lines since {t0}; {len(rp)} RP_ records for this role's 2 requests "
                f"(client ports {sorted(ports)}); profiler notices {len(notes)}; "
                f"{time.time() - t_req:.1f} s after the requests"
            )
            if rp or st in (401, 403) or time.time() - t1 > limit:
                run.block("\n".join(notes[:8] + rp[:12]) or "(none)")
                return len(rp)
            time.sleep(5)

    poll("during capture (profiler running)", 30)
    r.call(
        "POST",
        "/mgmt/tm/ltm/rule-profiler",
        {"command": "stop", "name": name},
        note="stop",
    )
    time.sleep(2)
    poll("after stop", 60)
    r.call("DELETE", pp, note="cleanup")
    short = name.split("/")[-1]
    if run.exists("ltm rule-profiler", short):
        run.w(
            "root: profiler still present after the role's delete; root stops and deletes it"
        )
        run.tmsh(
            f"tmsh stop ltm rule-profiler {short}; tmsh delete ltm rule-profiler {short}"
        )
    run.w(
        f"CLEANUP-PROOF ltm rule-profiler {short} = "
        f"{'absent (ok)' if not run.exists('ltm rule-profiler', short) else 'STILL PRESENT (FAIL)'}"
    )
    _ = st_start


def step4(r: Rest) -> None:
    run = r.run
    run.section(f"[{r.code}] step 4: network observations")
    s = socket.create_connection(VIP, timeout=10)
    s.sendall(f"GET /fu21/api/{r.code}/hold HTTP/1.1\r\nHost: lab\r\n\r\n".encode())
    buf = b""
    while b"backend" not in buf:
        buf += s.recv(4096)
    run.w(
        f"client: one keep-alive connection from local port {s.getsockname()[1]}, held open"
    )
    r.call(
        "GET",
        f"/mgmt/tm/sys/connection?options=cs-server-port,{VIP[1]},all-properties",
        show=6000,
    )
    cmd = (
        f'-c "timeout -s KILL 8 tcpdump -l -nn -S -tt -c 12 -i 0.0:nnn '
        f"'(port {VIP[1]} or port {BACKEND_PORT})' 2>&1 | cut -c1-220\""
    )
    res: dict = {}

    def bash():
        res["r"] = r.call(
            "POST",
            "/mgmt/tm/util/bash",
            {"command": "run", "utilCmdArgs": cmd},
            show=5000,
            note="bounded tcpdump (headers only, 12 packets, 8 s)",
        )

    th = threading.Thread(target=bash)
    th.start()
    time.sleep(2.5)
    try:
        s.sendall(
            f"GET /fu21/api/{r.code}/hold2 HTTP/1.1\r\nHost: lab\r\n\r\n".encode()
        )
        got = b""
        while b"backend" not in got:
            chunk = s.recv(4096)
            if not chunk:
                break
            got += chunk
        status_line = got.split(b"\r\n", 1)[0]
        run.w(f"client: second request on the held connection -> {status_line!r}")
    except OSError as e:
        run.w(f"client: second request on the held connection failed: {e!r}")
    th.join()
    s.close()


def main() -> None:
    run = Run(
        CASE,
        "iControl REST minimum privilege: attach, legacy timing, rule profiler, flow data",
    )
    run.inventory()
    srv = http.server.ThreadingHTTPServer(("0.0.0.0", BACKEND_PORT), Echo)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    run.w(f"backend: HTTP/1.1 keep-alive echo on 192.168.9.80:{BACKEND_PORT}")
    setup(run)
    run.w(f"management endpoint: {MGMT} (single-NIC VE: httpd ssl-port 8443)")
    only = set(sys.argv[1:])
    for code, role in ROLES:
        if only and code not in only:
            continue
        run.section(f"======== role {role} ({USER_PREFIX}{code}) ========")
        r = make_user(run, code, role)
        try:
            auth(r)
            step1(r)
            step2(r)
            step3(r)
            step4(r)
        finally:
            root_reset_rules(run, [RULE0])
            if r.token:
                r.call(
                    "DELETE",
                    f"/mgmt/shared/authz/tokens/{r.token}",
                    note="revoke own token",
                )
            run.w(f"root check after role: {rules_now(run)}")
    srv.shutdown()


if __name__ == "__main__":
    main()
