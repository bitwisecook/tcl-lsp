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

"""A tiny standalone report web server (stdlib only, no extra dependencies).

Serves the shared builder page and generates reports server-side via
:func:`f5report.build_report`. The same page (``frontend/src/pages/input.ts``)
drives this server through its ``ServerBackend``; uploaded UCS files are spilled
to a temp file so the full SSL-cert PEMs are recovered. Run with
``f5-report-web``.

Forensics stays empty on this path (the UCS member inventory is a wasm/Rust-only
feature); everything else matches the CLI.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import signal
import tempfile
import threading
import uuid as _uuid
from email.errors import (
    MultipartInvariantViolationDefect,
    NoBoundaryInMultipartDefect,
    StartBoundaryNotFoundDefect,
)
from email.message import Message
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from importlib import resources
from typing import Any
from urllib.parse import urlsplit

from . import _engine, engine_version, load_paths
from .report import build_report

# ---- shared builder page (inlined, self-contained) -------------------------


def _input_page() -> str:
    """Render the shared builder page with the ServerBackend (no wasm payload)."""
    tmpl = (
        resources.files("f5report.templates").joinpath("input.html").read_text("utf-8")
    )
    css = resources.files("f5report.templates").joinpath("input.css").read_text("utf-8")
    js = resources.files("f5report.templates").joinpath("input.js").read_text("utf-8")
    # Same self-contained CSP as the standalone app and the generated report,
    # but `connect-src 'self'` (not 'none'): this page's ServerBackend POSTs the
    # config to this same server's /probe and /generate. No external origin is
    # ever reachable, so nothing is uploaded off-box.
    csp = (
        "default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval'; "
        "style-src 'unsafe-inline'; img-src data: blob:; connect-src 'self'; "
        "base-uri 'none'; form-action 'none'"
    )
    tmpl = tmpl.replace("__CSP__", csp)
    tmpl = tmpl.replace("__STYLES__", f"<style>{css}</style>")
    tmpl = tmpl.replace("__WASM_PAYLOAD__", "")  # no wasm → the page uses ServerBackend
    tmpl = tmpl.replace("__INPUT_JS__", f"<script>{js}</script>")
    # Project marks, inlined as <svg> (the same files the report embeds).
    for token, svg in (
        ("__LOGO_F5Q__", "logo-f5q.svg"),
        ("__LOGO_TCL_LSP__", "logo-tcl-lsp.svg"),
        ("__LOGO_TCL_LSP_DARK__", "logo-tcl-lsp-dark.svg"),
    ):
        mark = resources.files("f5report.vendor").joinpath(svg).read_text("utf-8")
        tmpl = tmpl.replace(token, mark)
    return tmpl


# ---- minimal multipart/form-data parser (binary-safe) ----------------------


class Part:
    __slots__ = ("data", "filename", "name")

    def __init__(self, name: str, filename: str | None, data: bytes) -> None:
        self.name = name
        self.filename = filename
        self.data = data


def _parse_multipart(body: bytes, content_type: str) -> list[Part]:
    """Parse a browser multipart form without decoding the file bytes."""
    media = Message()
    media["Content-Type"] = content_type
    boundary = media.get_boundary()
    if (
        media.get_content_type() != "multipart/form-data"
        or boundary is None
        or re.fullmatch(r"[a-zA-Z0-9'()+_,./:=? -]{1,70}", boundary) is None
        or boundary.endswith(" ")
    ):
        raise ValueError("invalid multipart Content-Type")
    sep = b"--" + boundary.encode("ascii")
    if body in (sep + b"--", sep + b"--\r\n"):
        return []
    if not body.startswith(sep + b"\r\n"):
        raise ValueError("missing multipart opening boundary")
    delimiter = re.compile(rb"\r\n" + re.escape(sep) + rb"(--)?(?:\r\n|\Z)")
    parts: list[Part] = []
    start = len(sep) + 2
    for match in delimiter.finditer(body, start):
        head_end = body.find(b"\r\n\r\n", start, match.start())
        if head_end == -1:
            raise ValueError("invalid multipart part headers")
        headers = Message()
        for line in body[start:head_end].decode("utf-8", "replace").split("\r\n"):
            key, colon, value = line.partition(":")
            if not colon or re.fullmatch(r"[a-zA-Z0-9-]+", key) is None:
                raise ValueError("invalid multipart part headers")
            headers[key] = value.strip()
        name = headers.get_param("name", header="Content-Disposition")
        filename = headers.get_filename()
        if (
            len(headers.get_all("Content-Disposition", [])) != 1
            or headers.get_content_disposition() != "form-data"
            or not isinstance(name, str)
            or not name
        ):
            raise ValueError("invalid multipart Content-Disposition")
        parts.append(Part(name, filename, body[head_end + 4 : match.start()]))
        if match.group(1):
            return parts
        start = match.end()
    raise ValueError("missing multipart closing boundary")


_UNSAFE_UPLOAD_CHARS = re.compile(r"[^A-Za-z0-9._-]")


def _upload_basename(filename: str | None) -> str:
    """Reduce a client-supplied upload filename to a bare, inert basename.

    ``os.path.basename`` alone is not enough: on POSIX it keeps Windows
    separators and drive letters, and it lets ``.``, ``..`` and the empty name
    through. The extension survives because `load_paths` dispatches on it.
    """
    name = (filename or "").replace("\\", "/").rsplit("/", 1)[-1]
    return _UNSAFE_UPLOAD_CHARS.sub("_", name).lstrip(".") or "upload"


# ---- request handling ------------------------------------------------------

_GET_ROUTES = {"/", "/index.html", "/version", "/manual"}
_POST_ROUTES = {"/probe", "/generate", "/architecture", "/enrich"}
_LOOPBACK_HOSTS = {"127.0.0.1", "localhost", "[::1]"}


def _authority(value: str, default_port: int = 80) -> str:
    if (
        re.fullmatch(r"(?:[a-zA-Z0-9._-]+|\[[a-fA-F0-9:.]+\])(?::[0-9]+)?", value)
        is None
    ):
        raise ValueError("invalid Host header")
    parsed = urlsplit("//" + value)
    if not parsed.hostname or parsed.netloc != value:
        raise ValueError("invalid Host header")
    host = parsed.hostname
    if ":" in host:
        host = f"[{host}]"
    return host if parsed.port in (None, default_port) else f"{host}:{parsed.port}"


def _origin(value: str) -> str:
    if re.fullmatch(r"https?://[a-zA-Z0-9.\[\]:_-]+", value, re.IGNORECASE) is None:
        raise ValueError("invalid Origin header")
    parts = urlsplit(value)
    authority = _authority(parts.netloc, 443 if parts.scheme == "https" else 80)
    return f"{parts.scheme}://{authority}"


class _Handler(BaseHTTPRequestHandler):
    server_version = "f5report-web"

    def _send(
        self, code: int, body: bytes, ctype: str, extra: dict | None = None
    ) -> None:
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        for k, v in (extra or {}).items():
            self.send_header(k, str(v))
        self.end_headers()
        self.wfile.write(body)

    def _text(
        self, code: int, text: str, ctype: str = "text/plain; charset=utf-8", extra=None
    ):
        self._send(code, text.encode("utf-8"), ctype, extra)

    def _read_body(self) -> bytes:
        lengths = self.headers.get_all("Content-Length", [])
        if (
            self.headers.get_all("Transfer-Encoding")
            or len(lengths) != 1
            or re.fullmatch(r"[0-9]{1,18}", lengths[0]) is None
        ):
            raise ValueError("invalid Content-Length")
        length = int(lengths[0])
        body = self.rfile.read(length)
        if len(body) != length:
            raise ValueError("incomplete request body")
        return body

    def _validate_headers(self) -> None:
        hosts = self.headers.get_all("Host", [])
        origins = self.headers.get_all("Origin", [])
        # http.client uses the email header parser on the headers alone.
        # Multipart body validation happens after the body has been read.
        mime_body_defects = (
            MultipartInvariantViolationDefect,
            NoBoundaryInMultipartDefect,
            StartBoundaryNotFoundDefect,
        )
        if (
            len(hosts) != 1
            or len(origins) > 1
            or any(not isinstance(d, mime_body_defects) for d in self.headers.defects)
        ):
            raise ValueError("invalid request headers")
        host = _authority(hosts[0])
        address = self.server.server_address
        if not isinstance(address, tuple):
            raise TypeError("invalid HTTP server address")
        bound_host, port = address[:2]
        if ":" in bound_host:
            bound_host = f"[{bound_host}]"
        default_hosts = _LOOPBACK_HOSTS | {bound_host}
        allowed_hosts = {_authority(f"{name}:{port}") for name in default_hosts}
        allowed_hosts.update(getattr(self.server, "allowed_hosts", ()))
        if host not in allowed_hosts:
            raise ValueError("Host header is not allowed")
        if origins:
            allowed_origins = {f"http://{host}"}
            allowed_origins.update(getattr(self.server, "allowed_origins", ()))
            if _origin(origins[0]) not in allowed_origins:
                raise ValueError("Origin header is not allowed")

    def _route(self, allowed: set[str]) -> str | None:
        path = self.path.partition("?")[0]
        if path in allowed:
            self._validate_headers()
            return path
        self._text(404, "not found")
        return None

    @staticmethod
    def _sources_from_parts(parts: list[Part], passphrase: str):
        """Spill uploaded files to a temp dir and load them (UCS extract +
        full cert PEMs), returning (sources, tmpdir) — caller cleans tmpdir."""
        files = [p for p in parts if p.filename]
        tmp = tempfile.mkdtemp(prefix="f5report-")
        try:
            # `tmp` itself may sit behind a symlink (/var -> /private/var on
            # macOS), so both sides of the containment check are resolved.
            root = os.path.realpath(tmp)
            paths = []
            for i, p in enumerate(files):
                # One directory per upload. Two distinct names can sanitise to
                # the same basename ("prod east.ucs" and "prod_east.ucs"), and
                # in a shared directory the second would overwrite the first —
                # dropping one device from the report and duplicating another.
                # Renaming instead would not do: the basename is what
                # `_device_name` falls back to for a config with no hostname,
                # and the extension is how the engine spots a UCS.
                spill = os.path.join(root, str(i))
                os.mkdir(spill)
                dest = os.path.realpath(
                    os.path.join(spill, _upload_basename(p.filename))
                )
                if not dest.startswith(spill + os.sep):
                    raise ValueError(f"unsafe upload filename: {p.filename!r}")
                with open(dest, "wb") as fh:
                    fh.write(p.data)
                paths.append(dest)
            sources = load_paths(paths, passphrase=passphrase or None) if paths else []
        except Exception:
            _rmtree(tmp)
            raise
        return sources, tmp

    @staticmethod
    def _fields(parts: list[Part]) -> dict[str, str]:
        return {
            p.name: p.data.decode("utf-8", "replace") for p in parts if not p.filename
        }

    def do_GET(self) -> None:
        try:
            route = self._route(_GET_ROUTES)
        except ValueError as exc:
            self._text(400, str(exc))
            return
        if route in ("/", "/index.html"):
            self._text(200, _input_page(), "text/html; charset=utf-8")
        elif route == "/version":
            self._text(200, engine_version())
        elif route == "/manual":
            self._text(200, _engine.manual())

    def do_POST(self) -> None:
        try:
            route = self._route(_POST_ROUTES)
            if route is None:
                return
            types = self.headers.get_all("Content-Type", [])
            if len(types) != 1:
                raise ValueError("invalid Content-Type")
            parts = _parse_multipart(self._read_body(), types[0])
            fields = self._fields(parts)
            if route == "/probe":
                self._probe(parts, fields)
            elif route == "/generate":
                self._generate(parts, fields)
            elif route == "/architecture":
                self._architecture(fields)
            elif route == "/enrich":
                self._enrich(fields)
        except Exception as exc:  # noqa: BLE001 — surface a clean 400 to the client
            self._text(400, str(exc))

    def _probe(self, parts, fields) -> None:
        sources, tmp = self._sources_from_parts(parts, fields.get("passphrase", ""))
        try:
            count = sum(
                len(json.loads(_engine.list_secrets(text))) for _uri, text in sources
            )
        finally:
            _rmtree(tmp)
        self._text(200, json.dumps({"secretCount": count}), "application/json")

    def _generate(self, parts, fields) -> None:
        sources, tmp = self._sources_from_parts(parts, fields.get("passphrase", ""))
        try:
            if not sources:
                self._text(400, "no config files uploaded")
                return
            embed = fields.get("embedConsole", "true").lower() != "false"
            secret_total = sum(
                len(json.loads(_engine.list_secrets(t))) for _u, t in sources
            )
            html = build_report(
                sources,
                title=fields.get("title") or "F5 BIG-IP Configuration Report",
                embed_console=embed,
                master_key=fields.get("masterKey") or None,
                report_id=fields.get("reportId") or str(_uuid.uuid4()),
                manifest=fields.get("manifest") or None,
                vex_rules=fields.get("vexRules", ""),
                vex_complete=fields.get("vexComplete", "false").lower() == "true",
            )
        finally:
            _rmtree(tmp)
        locked = "1" if (secret_total > 0 and not fields.get("masterKey")) else "0"
        self._text(
            200,
            html,
            "text/html; charset=utf-8",
            {"X-Device-Count": len(sources), "X-Secrets-Locked": locked},
        )

    def _architecture(self, fields) -> None:
        out = _engine.build_architecture(
            fields.get("devices", "[]"), fields.get("manifest", "") or None
        )
        self._text(200, out, "application/json")

    def _enrich(self, fields) -> None:
        out = _engine.build_enrichment(
            fields.get("devices", "[]"), fields.get("architecture", "{}")
        )
        self._text(200, out, "application/json")

    def log_message(self, format: str, *args: Any) -> None:  # keep the console quiet
        # Signature must match BaseHTTPRequestHandler.log_message, which callers
        # may invoke with `format` as a keyword.
        pass


def _rmtree(path: str) -> None:
    import shutil

    shutil.rmtree(path, ignore_errors=True)


class _ReportServer(ThreadingHTTPServer):
    daemon_threads = False

    def __init__(self, host, port, allowed_hosts, allowed_origins):
        self.allowed_hosts = {_authority(value) for value in allowed_hosts}
        self.allowed_origins = {_origin(value) for value in allowed_origins}
        super().__init__((host, port), _Handler)

    def get_request(self):
        connection, address = super().get_request()
        connection.settimeout(30)
        return connection, address


def serve(
    host: str = "127.0.0.1",
    port: int = 8080,
    *,
    allowed_hosts: tuple[str, ...] = (),
    allowed_origins: tuple[str, ...] = (),
) -> None:
    """Run until interrupted and let active requests finish during shutdown."""
    with _ReportServer(host, port, allowed_hosts, allowed_origins) as httpd:
        previous = None
        terminating = False
        if threading.current_thread() is threading.main_thread():

            def terminate(_signum, _frame):
                nonlocal terminating
                if not terminating:
                    terminating = True
                    threading.Thread(target=httpd.shutdown).start()

            previous = signal.signal(signal.SIGTERM, terminate)
        try:
            bound_port = httpd.server_address[1]
            print(
                f"f5report web server on http://{host}:{bound_port}  (Ctrl-C to stop)",
                flush=True,
            )
            httpd.serve_forever()
        except KeyboardInterrupt:
            # The server context manager closes the socket on Ctrl-C.
            pass
        finally:
            if previous is not None:
                signal.signal(signal.SIGTERM, previous)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        prog="f5-report-web", description="Serve the BIG-IP report builder."
    )
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=8080)
    ap.add_argument("--allow-host", action="append", default=[], metavar="HOST[:PORT]")
    ap.add_argument("--allow-origin", action="append", default=[], metavar="URL")
    args = ap.parse_args(argv)
    try:
        serve(
            args.host,
            args.port,
            allowed_hosts=tuple(args.allow_host),
            allowed_origins=tuple(args.allow_origin),
        )
    except ValueError as exc:
        ap.error(str(exc))
    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
