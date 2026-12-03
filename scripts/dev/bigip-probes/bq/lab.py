#!/usr/bin/env python3
# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Drive one BIG-IP question probe: load, attach, send traffic, collect, clean up.

Every object a probe creates is named ``bnc_*`` and is checked absent before
creation and after deletion. ``tmsh save sys config`` is never run. The
appliance and traffic host come from the environment:

    BQ_BIGIP   ssh target of the appliance        (default root@192.168.9.24)
    BQ_CLIENT  ssh target of the client/backend   (default root@192.168.9.80)
    BQ_SSH     extra ssh options, split on spaces (default none)

The probe files under ``evidence/bigip/questions`` say which function of this
module each answer used; ``python3 lab.py --help`` lists the commands.
"""

from __future__ import annotations

import argparse
import json
import os
import shlex
import subprocess
import time
import uuid

BIGIP = os.environ.get("BQ_BIGIP", "root@192.168.9.24")
CLIENT = os.environ.get("BQ_CLIENT", "root@192.168.9.80")
SSH = ["ssh", "-o", "BatchMode=yes", *os.environ.get("BQ_SSH", "").split()]
VIP = os.environ.get("BQ_VIP", "192.168.9.24")
PORT = int(os.environ.get("BQ_PORT", "19912"))
BACKEND_PORT = int(os.environ.get("BQ_BACKEND_PORT", "19913"))
CLIENT_ADDR = os.environ.get("BQ_CLIENT_ADDR", "192.168.9.80")


def sh(
    target: str, command: str, stdin: str | None = None, timeout: int = 300
) -> subprocess.CompletedProcess:
    return subprocess.run(
        [*SSH, target, command],
        check=False,
        input=stdin,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="surrogateescape",
        timeout=timeout,
    )


def bigip(
    command: str, stdin: str | None = None, timeout: int = 300
) -> subprocess.CompletedProcess:
    return sh(BIGIP, command, stdin, timeout)


def client(command: str, timeout: int = 120) -> subprocess.CompletedProcess:
    return sh(CLIENT, command, None, timeout)


def exists(kind: str, name: str) -> bool:
    return bigip(f"tmsh list {kind} {name} >/dev/null 2>&1").returncode == 0


def load(conf: str, verify: bool = False) -> tuple[int, str]:
    """Merge a configuration fragment; return (exit status, loader output)."""
    tag = uuid.uuid4().hex[:8]
    path = f"/var/tmp/bnc_{tag}.conf"
    bigip(f"cat > {path}", stdin=conf)
    res = bigip(
        f'tmsh -q load sys config merge file {path} {"verify" if verify else ""} 2>&1; echo "rc=$?"; rm -f {path}'
    )
    out = res.stdout.rstrip().splitlines()
    rc = int(out[-1].split("=", 1)[1]) if out and out[-1].startswith("rc=") else -1
    return rc, "\n".join(out[:-1])


def rest(method: str, path: str, body: dict | None = None) -> tuple[int, str]:
    """iControl REST on the appliance's local port (8100, local trust); returns (HTTP status, body)."""
    data = json.dumps(body) if body is not None else ""
    res = bigip(
        f"curl -s -u admin: -X {method} -H 'Content-Type: application/json' "
        f"{'--data-binary @-' if body is not None else ''} -w '\\n%{{http_code}}' http://localhost:8100{path}",
        stdin=data,
    )
    text, _, code = res.stdout.rpartition("\n")
    return int(code or 0), text


def rest_rule(name: str, definition: str) -> tuple[int, str]:
    """Create an iRule through REST, so the text reaches mcpd's rule loader without the tmsh config parser."""
    return rest(
        "POST",
        "/mgmt/tm/ltm/rule",
        {
            "name": name.split("/")[-1],
            "partition": name.split("/")[1],
            "apiAnonymous": definition,
        },
    )


def tmsh(*commands: str) -> str:
    return bigip("; ".join(f"tmsh -q {c} 2>&1" for c in commands)).stdout


def log_mark() -> int:
    return int(bigip("wc -l < /var/log/ltm").stdout.strip() or 0)


def log_since(mark: int, pattern: str) -> list[str]:
    res = bigip(
        f"tail -n +{mark + 1} /var/log/ltm | grep -a -- {shlex.quote(pattern)} || true"
    )
    return res.stdout.splitlines()


def tmm_lines(lines: list[str], tag: str) -> list[str]:
    """Strip syslog prefixes: keep the text from ``tag`` onward and the TMM process."""
    out = []
    for line in lines:
        i = line.find(tag)
        if i >= 0:
            proc = ""
            for word in line.split():
                if word.startswith("tmm") and word.endswith("]:"):
                    proc = word[:-1]
                    break
            if proc:
                out.append(proc + " " + line[i:])
    return out


def delete(*objects: tuple[str, str]) -> list[str]:
    """Delete objects and prove each is gone; return problems. Objects that refer to each other (a rule calling
    another rule's proc, a pool member's node) may need another pass, so passes repeat while any delete succeeds."""
    left = [o for o in objects if exists(*o)]
    while left:
        for kind, name in left:
            tmsh(f"delete {kind} {name}")
        still = [o for o in left if exists(*o)]
        if len(still) == len(left):
            # Mutual references (two rules calling each other's procs) need one delete naming both.
            for kind in {k for k, _ in still}:
                tmsh(f"delete {kind} " + " ".join(n for k, n in still if k == kind))
            still = [o for o in still if exists(*o)]
            if len(still) == len(left):
                break
        left = still
    return [f"STILL PRESENT {kind} {name}" for kind, name in left]


def require_absent(*objects: tuple[str, str]) -> None:
    for kind, name in objects:
        if exists(kind, name):
            raise SystemExit(f"name in use: {kind} {name}")


def ensure_backend(port: int | None = None) -> None:
    """A tiny HTTP backend on the client host, answering 'backend <path>' (with `:port` when not the default)."""
    BP = port or BACKEND_PORT
    probe = client(f"curl -s -m 2 http://127.0.0.1:{BP}/ping || true").stdout
    if (
        probe.startswith("backend")
        and "v2" in client(f"cat /var/tmp/bnc_backend{BP}.ver 2>/dev/null").stdout
    ):
        return
    code = (
        "import http.server,socketserver\n"
        "class H(http.server.BaseHTTPRequestHandler):\n"
        "    protocol_version='HTTP/1.1'\n"
        "    def do_GET(self):\n"
        f"        b=('backend{'' if BP == BACKEND_PORT else ':' + str(BP)} '+self.path+' '+'|'.join(f'{{k}}={{v}}' for k,v in self.headers.items())+'\\n').encode()\n"
        "        self.send_response(200);self.send_header('Content-Length',str(len(b)));self.end_headers();self.wfile.write(b)\n"
        "    def do_POST(self):\n"
        "        n=int(self.headers.get('Content-Length') or 0); body=self.rfile.read(n).decode('latin-1')\n"
        f"        b=('backend{'' if BP == BACKEND_PORT else ':' + str(BP)} '+self.path+' body='+body+'\\n').encode()\n"
        "        self.send_response(200);self.send_header('Content-Length',str(len(b)));self.end_headers();self.wfile.write(b)\n"
        "    def log_message(self,*a):pass\n"
        "socketserver.ThreadingTCPServer.allow_reuse_address=True\n"
        f"socketserver.ThreadingTCPServer(('0.0.0.0',{BP}),H).serve_forever()\n"
    )
    client(f"pkill -f 'bnc_backend{BP}[.]py'; echo v2 > /var/tmp/bnc_backend{BP}.ver")
    client(
        f"cat > /var/tmp/bnc_backend{BP}.py <<'EOF'\n{code}EOF\nsetsid nohup python3 /var/tmp/bnc_backend{BP}.py </dev/null >/dev/null 2>&1 &"
    )
    time.sleep(1)


def vs_conf(
    rules: list[str],
    profiles: str = "tcp {} http {}",
    pool: bool = True,
    name: str = "/Common/bnc_vs",
    port: int | None = None,
    extra: str = "",
) -> str:
    rl = " ".join(rules)
    pool_line = "pool /Common/bnc_pool\n" if pool else ""
    return (
        f"ltm virtual {name} {{\n destination {VIP}:{port or PORT}\n mask 255.255.255.255\n"
        f" ip-protocol {'udp' if profiles.lstrip().startswith('udp') else 'tcp'}\n"
        f" profiles {{ {profiles} }}\n {pool_line}"
        + (
            ""
            if "source-address-translation" in extra
            else " source-address-translation { type automap }\n"
        )
        + f" rules {{ {rl} }}\n{extra}}}\n"
    )


POOL_CONF = (
    "ltm pool /Common/bnc_pool {\n members { "
    + f"{CLIENT_ADDR}:{BACKEND_PORT} {{ address {CLIENT_ADDR} }}"
    + " }\n monitor none\n}\n"
)


def run_case(
    rules: dict[str, str],
    traffic: list[str],
    tag: str,
    profiles: str = "tcp {} http {}",
    pool: bool = True,
    wait: float = 2.0,
    extra_conf: str = "",
    extra_objects: tuple = (),
    vs_extra: str = "",
    attach: bool = True,
    attach_rules: list[str] | None = None,
    via: str = "tmsh",
    extra_list: list[str] | None = None,
) -> dict:
    """Load ``rules`` (name -> body), attach in order, run client commands, collect lines containing tag."""
    objects = [
        ("ltm virtual", "/Common/bnc_vs"),
        *[("ltm rule", n) for n in rules],
        *extra_objects,
    ]
    if pool:
        objects.append(("ltm pool", "/Common/bnc_pool"))
    require_absent(*objects)
    if pool:
        ensure_backend()
    result: dict = {
        "attach_rules": attach_rules,
        "tag": tag,
        "rules": rules,
        "profiles": profiles,
        "load": [],
        "traffic": [],
    }
    try:
        conf = extra_conf + (POOL_CONF if pool else "")
        for name, body in rules.items():
            conf += f"ltm rule {name} {{\n{body}\n}}\n"
        mark = log_mark()
        if via == "rest":
            result["via"] = "rest"
            if extra_conf or pool:
                result["load"].append(
                    dict(
                        zip(
                            ("rc", "out"),
                            load(extra_conf + (POOL_CONF if pool else "")),
                        ),
                        what="setup",
                    )
                )
            rc = 0
            for name, body in rules.items():
                code, text = rest_rule(name, body)
                if code != 200:
                    try:
                        text = json.loads(text).get("message", text)
                    except ValueError:
                        pass
                    rc = 1
                result["load"].append(
                    {
                        "rc": code,
                        "out": text if code != 200 else "",
                        "what": "rest",
                        "rule": name,
                    }
                )
        else:
            rc, out = load(conf)
            result["load"].append({"rc": rc, "out": out})
        if rc == 0 and attach:
            rc2, out2 = load(
                vs_conf(attach_rules or list(rules), profiles, pool, extra=vs_extra)
            )
            result["load"].append({"rc": rc2, "out": out2, "what": "virtual"})
            if rc2 == 0:
                for cmd in extra_list or []:
                    out3 = bigip(cmd + " 2>&1").stdout.rstrip()
                    result.setdefault("extra", []).append(f"APPLIANCE $ {cmd}\n{out3}")
                for cmd in traffic:
                    res = client(cmd)
                    result["traffic"].append(
                        {
                            "cmd": cmd,
                            "rc": res.returncode,
                            "out": res.stdout,
                            "err": res.stderr,
                        }
                    )
        time.sleep(wait)
        result["log"] = tmm_lines(log_since(mark, tag), tag)
        result["errors"] = log_since(mark, "TCL error")
        result["rst"] = [
            l[l.find("RST sent") :]
            for l in log_since(mark, "RST sent")
            if f":{PORT} " in l or f":{BACKEND_PORT}," in l or f":{BACKEND_PORT} " in l
        ]
    finally:
        result["cleanup"] = delete(*objects)
    return result


def main() -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument(
        "case",
        help="JSON file: {rules:{name:body}, traffic:[cmd], tag, profiles?, pool?}",
    )
    a = ap.parse_args()
    with open(a.case) as _json_stream:
        spec = json.load(_json_stream)
    print(json.dumps(run_case(**spec), indent=1))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())


# ---- tmsh-hosted contexts -------------------------------------------------------------------------

EMIT = {
    "cli": 'proc bq_emit {label value} { regsub -all {[\\r\\n]+} $value { / } value; puts "BQ|cli|$label|$value" }',
    # scriptd throttles tmsh::log after a few messages per invocation, so these contexts append to a file.
    "iapp": 'proc bq_emit {label value} { regsub -all {[\\r\\n]+} $value { / } value; set f [open OUTFILE a]; puts $f "BQ|iapp|$label|$value"; close $f }',
    "icall": 'proc bq_emit {label value} { regsub -all {[\\r\\n]+} $value { / } value; set f [open OUTFILE a]; puts $f "BQ|icall|$label|$value"; close $f }',
}


def context_script(ctx: str, body: str) -> str:
    """The exact Tcl text a context runs: the emitter, then the probe body."""
    return EMIT[ctx] + "\n" + body


def run_cli(body: str, name: str = "/Common/bnc_cq", args: str = "") -> dict:
    require_absent(("cli script", name))
    text = EMIT["cli"] + "\nproc script::run {} {\n" + body + "\n}\n"
    conf = f"cli script {name} {{\n{text}}}\n"
    res: dict = {"context": "cli", "script": conf}
    try:
        rc, out = load(conf)
        res["load"] = [{"rc": rc, "out": out}]
        if rc == 0:
            r = bigip(f'tmsh -q run cli script {name} {args} 2>&1; echo "rc=$?"')
            lines = r.stdout.rstrip().splitlines()
            res["run_rc"] = lines[-1]
            res["stdout"] = lines[:-1]
    finally:
        res["cleanup"] = delete(("cli script", name))
    return res


def run_iapp(
    body: str,
    name: str = "/Common/bnc_aq",
    presentation: str = "",
    create_args: str = "",
    raw_impl: bool = False,
    inspect: list[str] | None = None,
) -> dict:
    """Template by merge; service by `tmsh create sys application service`, so it lives in its `.app` folder
    (`/Common/bnc_aq_svc.app/bnc_aq_svc`) as a GUI- or REST-created service does. Creating the service runs the
    implementation; `execute-action definition` then runs it a second time."""
    svc_name = name.split("/")[-1] + "_svc"
    svc_path = f"/Common/{svc_name}.app/{svc_name}"
    require_absent(
        ("sys application service", svc_path), ("sys application template", name)
    )
    outfile = f"/var/tmp/bnc_bq_{uuid.uuid4().hex[:8]}.out"
    impl = (
        body if raw_impl else context_script("iapp", body).replace("OUTFILE", outfile)
    )
    conf = (
        f"sys application template {name} {{\n  actions {{ definition {{\n    implementation {{\n{impl}\n    }}\n"
        f"    presentation {{\n{presentation}\n    }}\n  }} }}\n}}\n"
    )
    create = f"tmsh -q create sys application service {svc_name} template {name} {create_args}"
    res: dict = {
        "context": "iapp",
        "script": conf,
        "implementation": impl,
        "create": create,
    }
    try:
        rc, out = load(conf)
        res["load"] = [{"rc": rc, "out": out}]
        if rc == 0:
            r = bigip(f'cd /Common; {create} 2>&1; echo "rc=$?"')
            res["create_rc"] = r.stdout.strip().splitlines()[-1]
            res["create_out"] = "\n".join(r.stdout.strip().splitlines()[:-1])
            res["log_create"] = bigip(
                f"cat {outfile} 2>/dev/null; rm -f {outfile}"
            ).stdout.splitlines()
            if res["create_rc"] == "rc=0":
                r = bigip(
                    f'tmsh -q modify sys application service {svc_path} execute-action definition 2>&1; echo "rc=$?"'
                )
                res["run_rc"] = r.stdout.strip().splitlines()[-1]
                res["run_out"] = "\n".join(r.stdout.strip().splitlines()[:-1])
                time.sleep(1)
                res["log"] = bigip(
                    f"cat {outfile} 2>/dev/null; rm -f {outfile}"
                ).stdout.splitlines()
            for cmd in inspect or []:
                res.setdefault("extra", []).append(
                    f"APPLIANCE $ {cmd}\n"
                    + bigip(cmd + " 2>&1; echo rc=$?").stdout.rstrip()
                )
                more = bigip(
                    f"cat {outfile} 2>/dev/null; rm -f {outfile}"
                ).stdout.splitlines()
                res["extra"].extend("LOG(after) " + l for l in more)
    finally:
        bigip(f"rm -f {outfile}")
        res["cleanup"] = delete(
            ("sys application service", svc_path), ("sys application template", name)
        )
    return res


def run_icall(body: str, name: str = "/Common/bnc_iq") -> dict:
    h = name + "_h"
    ev = "BNC_IQ_" + uuid.uuid4().hex[:6].upper()
    require_absent(("sys icall script", name), ("sys icall handler triggered", h))
    # A literal top-level proc in an iCall script is refused by mcpd (tcl user proc graph foreign key),
    # so the emitter is created at run time from a variable.
    # Literal command names are also checked at load, so the emitter is called through a variable.
    outfile = f"/var/tmp/bnc_bq_{uuid.uuid4().hex[:8]}.out"
    text = (
        "set bq_p {"
        + EMIT["icall"].replace("OUTFILE", outfile)
        + "}\neval $bq_p\nset bq_e bq_emit\n"
        + body.replace("bq_emit ", "$bq_e ")
    )
    conf = (
        f"sys icall script {name} {{\n  definition {{\n{text}\n  }}\n}}\n"
        f"sys icall handler triggered {h} {{\n  script {name}\n  subscriptions {{ run {{ event-name {ev} }} }}\n}}\n"
    )
    res: dict = {"context": "icall", "script": conf}
    try:
        log_mark()
        rc, out = load(conf)
        res["load"] = [{"rc": rc, "out": out}]
        if rc == 0:
            bigip(f"tmsh -q generate sys icall event {ev} context none 2>&1")
            for _ in range(10):
                time.sleep(2)
                res["log"] = bigip(f"cat {outfile} 2>/dev/null").stdout.splitlines()
                if any("|done|" in l for l in res["log"]):
                    break
    finally:
        res["cleanup"] = delete(
            ("sys icall handler triggered", h), ("sys icall script", name)
        )
        bigip(f"rm -f {outfile}")
    return res


def probe_body(obs: list[tuple[str, str]], chunk: int = 700) -> str:
    """Each labelled script runs under catch from a variable; long results are split into numbered chunks."""
    pairs = "\n".join(f"    {label} {{{script}}}" for label, script in obs)
    return (
        "set bq_obs {\n" + pairs + "\n}\n"
        "foreach {bq_l bq_s} $bq_obs {\n"
        "    set bq_c [catch {eval $bq_s} bq_r]\n"
        f'    if {{[string length $bq_r] <= {chunk}}} {{ bq_emit $bq_l "$bq_c|$bq_r"; continue }}\n'
        f"    for {{set bq_i 0}} {{$bq_i * {chunk} < [string length $bq_r]}} {{incr bq_i}} {{\n"
        f'        bq_emit "$bq_l#$bq_i" "$bq_c|[string range $bq_r [expr {{$bq_i * {chunk}}}] [expr {{$bq_i * {chunk} + {chunk - 1}}}]]"\n'
        "    }\n}\nbq_emit done 1"
    )


def run_tclsh(ver: str, body: str) -> dict:
    text = (
        'proc bq_emit {label value} { regsub -all {[\\r\\n]+} $value { / } value; puts "BQ|tclsh|$label|$value" }\n'
        + body
        + "\n"
    )
    path = f"/var/tmp/bnc_t{uuid.uuid4().hex[:6]}.tcl"
    bigip(f"cat > {path}", stdin=text)
    r = bigip(f'/usr/bin/tclsh{ver} {path} 2>&1; echo "rc=$?"; rm -f {path}')
    lines = r.stdout.rstrip().splitlines()
    return {
        "context": f"tclsh{ver}",
        "script": text,
        "run_rc": lines[-1],
        "stdout": lines[:-1],
    }


def run_tmm_ri(body: str, name: str = "/Common/bnc_rq") -> dict:
    """The same probe body in TMM RULE_INIT, with log local0. as the emitter (scripts held in a variable)."""
    tb = body.replace(
        "bq_emit $bq_l", 'log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l|'
    ).replace('"$bq_c|$bq_r"', '$bq_c|$bq_r"')
    tb = tb.replace(
        'bq_emit "$bq_l#$bq_i" "', 'log local0. "BQ|tmm[TMM::cmp_unit]|$bq_l#$bq_i|'
    ).replace("bq_emit done 1", 'log local0. "BQ|tmm[TMM::cmp_unit]|done|1"')
    rule = "when RULE_INIT {\n" + tb + "\n}"
    require_absent(("ltm rule", name))
    res = {"context": "tmm", "script": f"ltm rule {name} {{\n{rule}\n}}\n"}
    try:
        mark = log_mark()
        rc, out = load(res["script"])
        res["load"] = [{"rc": rc, "out": out}]
        time.sleep(2)
        res["log"] = sorted({l[l.find("BQ|") :] for l in log_since(mark, "BQ|tmm")})
    finally:
        res["cleanup"] = delete(("ltm rule", name))
    return res
