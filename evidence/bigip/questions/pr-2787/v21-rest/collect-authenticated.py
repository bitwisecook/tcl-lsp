# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Collect read-only route evidence from appliance loopback with temporary local users."""

import base64
import datetime
import hashlib
import http.client
import json
from pathlib import Path
import re
import secrets
import signal
import ssl
import subprocess
import sys
import time
from collections import deque
from urllib.parse import unquote, urlsplit

ROOTS = ("/mgmt/tm", "/mgmt/shared", "/mgmt/cm")
AREAS = tuple(
    "/mgmt/tm/" + n
    for n in ("sys", "cm", "ltm", "gtm", "security", "apm", "access", "pem")
)
SAMPLES = (
    "/mgmt/tm/sys/version",
    "/mgmt/tm/sys/provision",
    "/mgmt/tm/cm/device",
    "/mgmt/tm/cm/device-group",
    "/mgmt/tm/ltm/pool",
    "/mgmt/tm/ltm/virtual",
    "/mgmt/tm/ltm/rule",
    "/mgmt/tm/ltm/node",
    "/mgmt/tm/gtm/pool/a",
    "/mgmt/tm/gtm/server",
    "/mgmt/tm/gtm/wideip/a",
    "/mgmt/tm/security/firewall/rule-list",
    "/mgmt/tm/security/firewall/policy",
    "/mgmt/tm/apm/profile/access",
    "/mgmt/tm/access",
    "/mgmt/tm/pem/policy",
    "/mgmt/tm/task/sys/ucs",
)
SAFE_LEAF = ("/members", "/profiles", "/policies", "/rules", "/stats")
MAX_BODY = 2 * 1024 * 1024
MAX_DIRECTORY_GETS = 650
MAX_DYNAMIC_GETS = 120
MODE = sys.argv[1] if len(sys.argv) > 1 else "full"
CONTROL_TARGETS = (
    "/mgmt/tm/access/usecase-pack-info",
    "/mgmt/tm/gtm/wideip/a/~Common~restinv-v21-capture-20261212.invalid",
    "/mgmt/tm/gtm/wideip/a/~Common~restinv-v21-capture-20261212.invalid/stats",
)
cert = Path("/etc/httpd/conf/ssl.crt/server.crt").read_text()
fingerprint = hashlib.sha256(ssl.PEM_cert_to_DER_cert(cert)).digest()
used = []
redactions = {}


def receipt(kind, **fields):
    print(json.dumps(dict(record=kind, **fields), sort_keys=True), flush=True)


def tmsh(command):
    return subprocess.run(
        ["tmsh", "-q"],
        input=(command + "\nquit\n").encode(),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=25,
    )


def user_lookup(name):
    result = subprocess.run(
        ["tmsh", "-q", "-c", "list auth user " + name + " partition-access"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=15,
    )
    return result.returncode, result.stdout + result.stderr


def create(role):
    name = "restinv" + secrets.token_hex(7)
    status, output = user_lookup(name)
    if status == 0 or b"was not found" not in output:
        raise RuntimeError("could not establish disposable account absence")
    password = "R1!g-" + secrets.token_hex(24)
    used.append((name, role))
    tmsh(
        "create auth user "
        + name
        + " password "
        + password
        + " partition-access add { all-partitions { role "
        + role
        + " } } shell none"
    )
    status, output = user_lookup(name)
    receipt("account", role=role, created=status == 0, scope="all-partitions")
    if status != 0:
        return None
    return name, password


def secure_client():
    # The local TMSH setting selects this endpoint. Pin its configured certificate
    # before constructing any request that contains an Authorization header.
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    client = http.client.HTTPSConnection("localhost", 443, context=context, timeout=8)
    client.connect()
    if (
        hashlib.sha256(client.sock.getpeercert(binary_form=True)).digest()
        != fingerprint
    ):
        client.close()
        raise RuntimeError(
            "local HTTPS certificate does not match configured certificate"
        )
    return client


class Session:
    def __init__(self, user, role):
        self.auth = "Basic " + base64.b64encode(":".join(user).encode()).decode()
        self.role = role
        self.client = None

    def request(self, method, target, body=None):
        if method not in ("GET", "OPTIONS", "PATCH"):
            raise ValueError("unexpected method")
        if method == "PATCH" and target != "/mgmt/shared/authz/users/" + self.user[0]:
            raise ValueError("only the disposable principal may self-change a password")
        if path_for(target) != target:
            raise ValueError("invalid same-origin target")
        start = time.monotonic()
        row = dict(method=method, role=self.role, path=redact_link(target))
        data = None
        self.body = None
        try:
            if self.client is None or self.client.sock is None:
                self.client = secure_client()
            headers = {"Authorization": self.auth, "Accept": "application/json"}
            if body is not None:
                headers["Content-Type"] = "application/json"
            self.client.request(method, target, body=body, headers=headers)
            reply = self.client.getresponse()
            content = reply.read(MAX_BODY + 1)
            row.update(
                status=reply.status,
                reason=reply.reason,
                allow=reply.getheader("Allow", ""),
                mediaType=reply.getheader("Content-Type", ""),
                apiStatus=reply.getheader("X-F5-Api-Status", ""),
                bytesRead=len(content),
                truncated=len(content) > MAX_BODY,
                headers={
                    k.lower(): reply.getheader(k)
                    for k in (
                        "Date",
                        "Content-Length",
                        "Content-Type",
                        "Server",
                        "Allow",
                        "X-F5-Api-Status",
                        "Retry-After",
                        "WWW-Authenticate",
                    )
                    if reply.getheader(k) is not None
                },
            )
            if row["truncated"]:
                self.client.close()
            else:
                try:
                    self.body = content.decode("utf-8")
                    data = json.loads(self.body)
                except (UnicodeError, ValueError):
                    pass
            if isinstance(data, dict) and reply.status >= 400:
                row["errorEnvelope"] = {
                    k: data[k]
                    for k in ("code", "apiError", "kind")
                    if isinstance(data.get(k), (int, str))
                }
                msg = data.get("message", "")
                row["errorEnvelope"]["message"] = redact_error(msg)
        except (OSError, http.client.HTTPException, ValueError, RuntimeError) as exc:
            if self.client:
                self.client.close()
            row.update(error=type(exc).__name__)
        finally:
            time.sleep(max(0, 0.16 - (time.monotonic() - start)))
        return row, data


def path_for(link):
    if not isinstance(link, str) or any(c in link for c in "\r\n\t\\"):
        return None
    parsed = urlsplit(link)
    if parsed.netloc and (
        parsed.scheme != "https" or parsed.netloc not in ("localhost", "localhost:443")
    ):
        return None
    if not parsed.path.startswith("/mgmt/") or parsed.fragment:
        return None
    if any(part in (".", "..") for part in unquote(parsed.path).split("/")):
        return None
    return parsed.path + ("?" + parsed.query if parsed.query else "")


def key_alias(value):
    if value not in redactions:
        # The ordinal is scoped to this capture. Retain the natural key's shape.
        redactions[value] = "object" + str(len(redactions) + 1)
    return redactions[value]


def redact_link(link):
    target = path_for(link)
    if not target:
        return None
    parts = urlsplit(target)
    segments = parts.path.split("/")
    for i, segment in enumerate(segments):
        decoded = unquote(segment)
        if decoded.startswith("~"):
            tail = ":8080" if re.search(r":\d+$", decoded) else ""
            segments[i] = "~".join(
                ["", "Common"]
                + ["folder"] * max(0, decoded.count("~") - 2)
                + [key_alias(decoded) + tail]
            )
        elif (
            i > 2
            and segments[i - 2] == "providers"
            and segments[i - 1] in ("remote", "tmos")
        ):
            segments[i] = "<auth-provider-id>"
        elif decoded in ("admin", "device-context", "stats", "result"):
            continue
        elif i and (
            (
                segments[i - 1]
                in (
                    "tokens",
                    "users",
                    "device",
                    "device-group",
                    "ucs",
                    "commands",
                    "transaction",
                )
                and segment
                and segment not in ("stats", "result")
            )
            or re.fullmatch(r"\d{6,}|[0-9a-fA-F-]{24,}", segment)
        ):
            segments[i] = key_alias(decoded)
        elif i and segments[i - 1] in ("members", "profiles") and "~" in parts.path:
            if segment not in ("stats", "members", "profiles"):
                segments[i] = key_alias(decoded)
    query = []
    for piece in parts.query.split("&"):
        if re.fullmatch(r"(?:ver|\$top|\$skip)=\d+(?:\.\d+)*", piece):
            query.append(piece)
    prefix = "https://localhost" if urlsplit(link).netloc else ""
    return prefix + "/".join(segments) + ("?" + "&".join(query) if query else "")


def redact_error(message):
    if not isinstance(message, str):
        return ""
    # Keep exact common API messages that are intrinsically free of object data.
    if re.fullmatch(
        r"(?:Operation is not allowed on component /[-a-zA-Z0-9_/]+\.?|"
        r"Invalid path: /[-a-zA-Z0-9_/]+|"
        r"Please specify a user when making a request\.|"
        r"No log message found that matches query\. File may be empty\s*)",
        message,
    ):
        return message
    shared = re.search(r"\b[0-9a-fA-F]{8}:\d+\b", message)
    return (
        "object or request detail redacted" + (" (" + shared[0] + ")" if shared else "")
        if message
        else ""
    )


def field_links(data):
    if isinstance(data, list):
        for child in data:
            yield from field_links(child)
    if isinstance(data, dict):
        for key, child in data.items():
            if key.startswith("https://"):
                yield "stats-key", key
            if isinstance(child, str) and key.lower().endswith("link"):
                yield key, child
            else:
                yield from field_links(child)


def directory_items(data):
    if not isinstance(data, dict) or not isinstance(data.get("items"), list):
        return None
    links = []
    for item in data["items"]:
        if not isinstance(item, dict) or set(item) not in ({"link"}, {"reference"}):
            return None
        link = item.get("link") or item.get("reference", {}).get("link")
        if link:
            links.append(link)
    # Empty object collections often also have items: []; only native directory
    # shapes can contribute true advertisements.
    return (
        links
        if links or ("kind" in data and "collectionstate" not in data["kind"])
        else None
    )


def read_context(session):
    first, _ = session.request("GET", "/mgmt/tm")
    receipt("authentication", **first)
    # A fresh local principal may require a self-service password change.
    if first.get("status") in (401, 403):
        new_password = "R2!g-" + secrets.token_hex(24)
        row, _ = session.request(
            "PATCH",
            "/mgmt/shared/authz/users/" + session.user[0],
            json.dumps({"oldPassword": session.user[1], "password": new_password}),
        )
        receipt(
            "account-bootstrap",
            role=session.role,
            status=row.get("status"),
            error=row.get("error"),
        )
        if row.get("status") == 200:
            new_user = (session.user[0], new_password)
            session.__init__(new_user, session.role)
            session.user = new_user


def walk(session):
    routes = {}
    seen = set()
    queue = deque(ROOTS)
    while queue and len(seen) < MAX_DIRECTORY_GETS:
        target = queue.popleft()
        if target in seen:
            continue
        seen.add(target)
        row, data = session.request("GET", target)
        items = directory_items(data)
        links = []
        if items is not None:
            links = [(item, path_for(item)) for item in items]
            for link, path in links:
                if path and "~" not in path and "{" not in path:
                    canonical = path.split("?")[0]
                    routes.setdefault(canonical, set()).add(target.split("?")[0])
        next_link = data.get("nextLink") if isinstance(data, dict) else None
        next_target = path_for(next_link)
        if next_target and next_target.split("?")[0] == target.split("?")[0]:
            queue.appendleft(next_target)
        row.update(
            linkCount=len(links),
            nextLink=redact_link(next_link),
            rejectedLinks=sum(not path for _, path in links),
            directory=items is not None,
        )
        # The native directory document is safe to retain as a constrained
        # projection: retain link objects and pagination metadata exactly, with
        # only recognized same-origin URI fields eligible for output.
        if items is not None:
            row["resolver"] = dict(
                items=[
                    {
                        "link": redact_link(link),
                        "canonicalPath": redact_link(path).split("?")[0],
                    }
                    for link, path in links
                    if path
                ],
                nextLink=redact_link(next_link),
            )
            for key in (
                "kind",
                "generation",
                "lastUpdateMicros",
                "totalItems",
                "itemsPerPage",
                "pageIndex",
                "startIndex",
                "currentItemCount",
                "selfLink",
            ):
                if isinstance(data.get(key), (str, int)):
                    row["resolver"][key] = (
                        redact_link(data[key]) if key == "selfLink" else data[key]
                    )
        receipt("directory", **row)
        parents = {
            "/".join(p.split("/")[:i])
            for p in routes
            for i in range(4, len(p.split("/")))
        }
        scope_parents = sorted(set(routes) & parents)
        if target in ROOTS or any(
            path not in seen and path not in queue for path in scope_parents
        ):
            for path in (*AREAS, *scope_parents):
                if (
                    (path.startswith(AREAS) or path in AREAS)
                    and path not in seen
                    and path not in queue
                ):
                    if path.startswith(
                        ("/mgmt/tm/sys/crypto", "/mgmt/tm/sys/file", "/mgmt/tm/sys/ssl")
                    ):
                        continue
                    queue.append(path)
    receipt(
        "directory-completion",
        role=session.role,
        requests=len(seen),
        pending=len(queue),
        advertised=len(routes),
    )
    return routes


def dynamic_reads(session):
    queue = deque((path + "?$top=5", path) for path in SAMPLES)
    seen = set()
    sampled = set()
    while queue and len(seen) < MAX_DYNAMIC_GETS:
        target, seed = queue.popleft()
        if target in seen:
            continue
        seen.add(target)
        row, data = session.request("GET", target)
        links = []
        if isinstance(data, dict):
            for field, link in field_links(data):
                path = path_for(link)
                if not path:
                    continue
                links.append(
                    dict(
                        field=field,
                        link=redact_link(link),
                        path=redact_link(path).split("?")[0],
                    )
                )
                canonical = path.split("?")[0]
                if "~" in canonical and canonical.startswith(seed + "/"):
                    shape = re.sub(r"/~[^/]+", "/{key}", canonical)
                    if shape not in sampled and len(sampled) < 40:
                        sampled.add(shape)
                        check, _ = session.request("OPTIONS", canonical)
                        receipt("dynamic-options", **check)
                if field.lower() == "nextlink" and canonical == target.split("?")[0]:
                    queue.append((path, seed))
                elif (
                    "~" in canonical
                    and canonical.startswith(seed + "/")
                    and canonical.endswith(SAFE_LEAF)
                ):
                    queue.append((path, seed))
        row["links"] = links
        receipt("dynamic", **row)
    receipt(
        "dynamic-completion", role=session.role, requests=len(seen), pending=len(queue)
    )


def capture_root(session, target):
    row, data = session.request("GET", target)
    links = directory_items(data)
    if links is not None:
        if all(
            path_for(item)
            and re.fullmatch(
                r"(?:https://localhost(?::443)?)?/mgmt/[-A-Za-z0-9_./]+(?:\?ver=\d+(?:\.\d+)*)?",
                item,
            )
            for item in links
        ):
            safe_metadata = {
                key: val
                for key, val in data.items()
                if (
                    key
                    in (
                        "generation",
                        "lastUpdateMicros",
                        "totalItems",
                        "pageIndex",
                        "startIndex",
                        "itemsPerPage",
                        "currentItemCount",
                    )
                    and isinstance(val, int)
                )
                or (
                    key == "kind"
                    and isinstance(val, str)
                    and re.fullmatch(r"[-a-z:]+", val)
                )
                or (
                    key in ("selfLink", "nextLink")
                    and path_for(val)
                    and redact_link(val) == val
                )
            }
            items = []
            for item in data["items"]:
                if "link" in item:
                    items.append({"link": redact_link(item["link"])})
                else:
                    items.append(
                        {"reference": {"link": redact_link(item["reference"]["link"])}}
                    )
            row["resolver"] = {"items": items, **safe_metadata}
            row["omittedResolverFields"] = sorted(set(data) - row["resolver"].keys())
            if row["resolver"] == data:
                row["rawBody"] = session.body
    receipt("raw-resolver", **row)


def run():
    for role in ("admin",) if MODE != "full" else ("guest", "admin"):
        user = create(role)
        if not user:
            continue
        session = Session(user, role)
        session.user = user
        read_context(session)
        if role == "guest":
            for target in (*ROOTS, *AREAS, *SAMPLES):
                for method in ("GET", "OPTIONS"):
                    row, _ = session.request(method, target)
                    receipt("role-control", **row)
            if session.client:
                session.client.close()
            continue
        if MODE == "controls-only":
            for target in CONTROL_TARGETS:
                for method in ("GET", "OPTIONS"):
                    row, data = session.request(method, target)
                    row["links"] = [
                        {
                            "field": field,
                            "link": redact_link(link),
                            "path": redact_link(path).split("?")[0],
                        }
                        for field, link in field_links(data)
                        if (path := path_for(link))
                    ]
                    receipt("dynamic" if method == "GET" else "dynamic-options", **row)
            continue
        if MODE == "roots-only":
            for target in ROOTS:
                capture_root(session, target)
            continue
        for target in ROOTS:
            capture_root(session, target)
        routes = walk(session)
        for path, sources in sorted(routes.items()):
            row, _ = session.request("OPTIONS", path)
            receipt("options", advertisedBy=sorted(sources), **row)
        dynamic_reads(session)
        if session.client:
            session.client.close()


def terminate(signum, _frame):
    raise SystemExit(128 + signum)


signal.signal(signal.SIGTERM, terminate)
signal.signal(signal.SIGHUP, terminate)
try:
    receipt("capture", time=datetime.datetime.now(datetime.timezone.utc).isoformat())
    run()
except Exception as exc:
    receipt("capture-error", error=type(exc).__name__)
    sys.exit(1)
finally:
    for name, role in reversed(used):
        tmsh("delete auth user " + name)
        status, output = user_lookup(name)
        removed = status != 0 and b"was not found" in output
        receipt("cleanup", role=role, accountAbsent=removed)
        if not removed:
            sys.exit(2)
