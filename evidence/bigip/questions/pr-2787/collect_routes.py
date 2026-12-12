#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Collect LAB-02 into a scratch directory using an SSH lab host.

Usage: python3 collect_routes.py <output-directory> <ssh-host>
The destination host must grant the SSH principal tmsh user administration.
The driver uses one fresh admin account, revokes its token and removes it.
The live command worker runs over SSH and records OPTIONS status and Allow.
"""

import base64
import json
from pathlib import Path
import re
import secrets
import shlex
import subprocess
import sys
from urllib.parse import urlsplit

dest = Path(sys.argv[1]).resolve()
dest.mkdir(parents=True, exist_ok=True)
ssh = [
    "ssh",
    "-o",
    "BatchMode=yes",
    "-o",
    "ConnectTimeout=8",
    "-o",
    "StrictHostKeyChecking=yes",
    sys.argv[2],
    "bash -s",
]
known = {}
owned = []
tokens = []
stamp = secrets.token_hex(3)
tag = "lab2787" + stamp
runlog = (dest / ("standalone-" + stamp + ".txt")).open("w", buffering=1)


def log(s):
    for value, replacement in sorted(known.items(), key=lambda item: -len(item[0])):
        s = s.replace(value, replacement)
    s = re.sub(
        r"(?im)^((?:set-cookie|x-f5-auth-token|authorization):).*", r"\1 <redacted>", s
    )
    print(s, file=runlog)


def remote(script, timeout=40):
    return subprocess.run(
        ssh, input=script + "\n", text=True, capture_output=True, timeout=timeout
    )


def shell(ids, command, clean=None):
    log(f"[{ids}] $ {command}")
    p = remote(command)
    if clean:
        p.stdout = clean(p.stdout)
    log(p.stdout + p.stderr + f"[exit={p.returncode}]\n")
    return p


def tm(ids, command):
    return shell(ids, "tmsh -q -c " + shlex.quote(command))


def rest(ids, method, path, auth=None, body=None, save=None, transform=None):
    headers = []
    if isinstance(auth, tuple):
        user, pw = auth
        secret = base64.b64encode((user + ":" + pw).encode()).decode()
        known[secret] = "<basic-auth>"
        headers.append("Authorization: Basic " + secret)
        label = user + " Basic"
    elif auth:
        headers.append("X-F5-Auth-Token: " + auth)
        label = "token " + known.get(auth, "<invalid>")
    else:
        label = "anonymous"
    cmd = [
        "curl",
        "--silent",
        "--show-error",
        "--insecure",
        "--max-time",
        "15",
        "--include",
        "--request",
        method,
        "https://localhost:8443" + path,
    ]
    config = []
    for h in headers:
        config.append("header = " + json.dumps(h))
    if body is not None:
        config += [
            'header = "Content-Type: application/json"',
            "data = " + json.dumps(json.dumps(body)),
        ]
    cmd += ["--config", "-"]
    script = (
        shlex.join(cmd) + " <<'REST_CONFIG'\n" + "\n".join(config) + "\nREST_CONFIG"
    )
    log(
        f"[{ids}] {method} {path} [{label}]"
        + (f"\n> {json.dumps(body)}" if body is not None else "")
    )
    p = remote(script)
    head, sep, raw = p.stdout.partition("\n\n")
    try:
        data = json.loads(raw)
    except ValueError:
        data = None
    if (
        method == "POST"
        and path == "/mgmt/shared/authn/login"
        and isinstance(data, dict)
    ):
        token = data.get("token", {}).get("token")
        if token:
            known[token] = "<token:" + body["username"] + ">"
            tokens.append(token)
    if transform and isinstance(data, dict):
        transformed = transform(data)
        if transformed != data:
            raw = json.dumps(transformed, separators=(",", ":")) + "\n"
    if save and raw:
        (dest / save).write_text(head + sep + raw + "\n", encoding="utf-8")
        log(head + "\n[body in " + save + "]")
    else:
        log(head + sep + raw)
    log(p.stderr + f"[curl exit={p.returncode}]\n")
    return head, data


def create(ids, kind, name, args, missing=r"was not found|not found|does not exist"):
    pre = tm(ids, f"list {kind} {name}")
    if pre.returncode == 0 or not re.search(
        missing, pre.stdout + pre.stderr, flags=re.I
    ):
        raise RuntimeError("unsafe preflight for " + kind + " " + name)
    owned.append((ids, kind, name, missing))
    result = tm(ids, f"create {kind} {name} {args}")
    if result.returncode:
        raise RuntimeError("failed create " + kind + " " + name)


def user(code, role, scope="all-partitions"):
    name = tag + code
    pw = "Lab2787-!" + secrets.token_hex(20)
    new = "Lab2787-!" + secrets.token_hex(20)
    known[pw] = "<generated-initial-password>"
    known[new] = "<generated-replacement-password>"
    create(
        "LAB-04",
        "auth user",
        name,
        f"password {pw} partition-access add {{ {scope} {{ role {role} }} }} shell none",
    )
    rest("LAB-04 LAB-05", "GET", "/mgmt/tm/sys/version", (name, pw))
    head, _ = rest(
        "LAB-04",
        "PATCH",
        "/mgmt/shared/authz/users/" + name,
        (name, pw),
        {"oldPassword": pw, "password": new},
    )
    if " 200 " not in head:
        if role == "no-access":
            return (name, pw), None
        raise RuntimeError("self-change failed")
    head, data = rest(
        "LAB-04",
        "POST",
        "/mgmt/shared/authn/login",
        body={
            "username": name,
            "password": new,
            "loginProviderName": "tmos",
        },
    )
    return (name, new), data.get("token", {}).get("token")


probe_code = r"""
import http.client, json, ssl, sys, time

context = ssl._create_unverified_context()
connection = http.client.HTTPSConnection('localhost', 8443, context=context, timeout=5)
for route in routes:
    started = time.monotonic()
    try:
        connection.request('OPTIONS', route, headers={'X-F5-Auth-Token': token})
        response = connection.getresponse()
        headers = dict(response.getheaders())
        body = response.read(65537)
        if len(body) > 65536:
            connection.close()
        allow = next((v for k,v in headers.items() if k.lower() == 'allow'), '')
        row = {'path': route, 'status': response.status, 'allow': allow,
               'apiStatus': headers.get('X-F5-Api-Status', ''), 'bytesRead': len(body)}
    except Exception as exc:
        connection.close()
        row = {'path': route, 'error': type(exc).__name__}
    print(json.dumps(row), flush=True)
    time.sleep(max(0, 0.18 - (time.monotonic() - started)))
"""

log(
    "# LAB-02 advertised routes and method discovery, 21.1.0.1 build 0.0.26, disposable admin [All]."
)
log(
    "# OPTIONS at a maximum of 5.56 requests/sec, timeout 5 s, response read cap 65,537 bytes."
)
try:
    _, token = user("route", "admin")
    if not token:
        raise RuntimeError("route discovery did not obtain a token")
    routes = {}
    for suffix in ("tm", "shared", "cm"):
        route = "/mgmt/" + suffix
        _, data = rest(
            "LAB-02", "GET", route, token, save="inventory-" + suffix + ".http"
        )
        if not isinstance(data, dict):
            continue
        for item in data.get("items", []):
            link = item.get("link") or item.get("reference", {}).get("link")
            if link:
                parsed = urlsplit(link)
                if parsed.netloc == "localhost" and parsed.path.startswith("/mgmt/"):
                    routes.setdefault(parsed.path, {})["source"] = route
    route_paths = sorted(routes)
    log(
        "[LAB-02] Python http.client HTTPSConnection localhost:8443; request OPTIONS for each advertised static path."
    )
    log(f"[LAB-02] unique advertised static paths: {len(route_paths)}")
    runtime = (
        "token = " + repr(token) + "\nroutes = " + repr(route_paths) + "\n" + probe_code
    )
    shell_script = "python3 -u - <<'LAB_ROUTES'\n" + runtime + "\nLAB_ROUTES\n"
    p = subprocess.Popen(
        ssh,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    p.stdin.write(shell_script)
    p.stdin.close()
    path = dest / "LAB-02-21.1.0.1-0.0.26-routes.tsv"
    baseline_logs = [f for f in dest.glob("standalone-*.txt") if f != Path(runlog.name)]
    exercised = {}
    for f in baseline_logs:
        for line in f.read_text().splitlines():
            match = re.match(
                r"^\[(LAB-[0-9].*?)\] (GET|POST|PATCH|DELETE) (/mgmt/\S+)", line
            )
            if match:
                request = match[3].split("?")[0].split("/~")[0]
                request = re.sub(r"/<.*", "", request)
                exercised.setdefault(request, set()).update(match[1].split())
    with (
        path.open("w", buffering=1) as rows,
        (dest / "LAB-02-options.jsonl").open("w", buffering=1) as raw,
    ):
        print(
            "lab_id\tbuild\trole\tadvertised_by\tmodule\tpath\tclassification\toptions_status\tallow\tapi_status\tother_exchanges_at_inventory_start",
            file=rows,
        )
        received = 0
        for line in p.stdout:
            try:
                entry = json.loads(line)
            except ValueError:
                log("[LAB-02] remote diagnostic: " + line)
                continue
            received += 1
            route = entry["path"]
            parts = route.split("/")
            module = "/".join(parts[2:4])
            if route.endswith("/stats") or route == "/mgmt/tm/sys/connection":
                kind = "stats"
            elif route.startswith("/mgmt/tm/util/") or route in (
                "/mgmt/tm/sys/log",
                "/mgmt/tm/transaction",
            ):
                kind = "command-or-control"
            elif "GET" in entry.get("allow", "") and "POST" in entry.get("allow", ""):
                kind = "collection-candidate"
            elif "GET" in entry.get("allow", ""):
                kind = "resource-or-collection-candidate"
            elif "POST" in entry.get("allow", ""):
                kind = "command-or-collection-candidate"
            else:
                kind = "unclassified"
            print(line.rstrip("\n"), file=raw)
            print(
                "\t".join(
                    [
                        "LAB-02",
                        "21.1.0.1-0.0.26",
                        "admin [All]",
                        routes[route]["source"],
                        module,
                        route,
                        kind,
                        str(entry.get("status", entry.get("error", ""))),
                        entry.get("allow", ""),
                        entry.get("apiStatus", ""),
                        " ".join(sorted(exercised.get(route, ()))),
                    ]
                ),
                file=rows,
            )
    status = p.wait()
    log(f"[LAB-02] OPTIONS driver exit={status}, rows={received}")
    if status or received != len(route_paths):
        raise RuntimeError("the OPTIONS sweep was incomplete")
finally:
    for token in list(tokens):
        rest("LAB-04 LAB-02", "DELETE", "/mgmt/shared/authz/tokens/" + token, token)
    for ids, kind, name, missing in reversed(owned):
        tm(ids, f"delete {kind} {name}")
        tm(ids, f"list {kind} {name}")
    runlog.close()
