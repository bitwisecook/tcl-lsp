# tcl-lsp — a language server and toolchain for Tcl
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Tests for the stdlib f5report web server."""

from __future__ import annotations

import os
import signal
import subprocess
import sys
import threading
import urllib.error
import urllib.request

import pytest
from f5report import web


@pytest.fixture()
def server():
    srv = web._ReportServer("127.0.0.1", 0, ("report.test",), ("https://report.test",))
    port = srv.server_address[1]
    t = threading.Thread(target=srv.serve_forever, daemon=True)
    t.start()
    try:
        yield f"http://127.0.0.1:{port}"
    finally:
        srv.shutdown()
        srv.server_close()


def _get(url: str) -> str:
    return urllib.request.urlopen(url, timeout=10).read().decode()


def test_builder_page_and_version(server):
    page = _get(server + "/")
    assert "selectBackend" in page  # the shared input controller
    # The __CSP__ placeholder is substituted, and the server page's policy allows
    # only same-origin connections (its ServerBackend POSTs to /generate) — never
    # an external origin, and never a leftover unsubstituted placeholder.
    assert "__CSP__" not in page
    assert "Content-Security-Policy" in page and "connect-src 'self'" in page
    assert _get(server + "/version").strip()  # engine version string
    assert "F5 QUERY DSL" in _get(server + "/manual")  # embedded manual


def test_generate_plaintext_config(server):
    boundary = "BND"
    scf = b"ltm virtual /Common/vs { destination 10.0.0.1:443 }\n"
    body = (
        (
            f'--{boundary}\r\nContent-Disposition: form-data; name="files"; '
            f'filename="bigip.conf"\r\n\r\n'
        ).encode()
        + scf
        + b"\r\n"
    )
    for name, val in (("title", "My Report"), ("reportId", "abc-123")):
        body += (
            f'--{boundary}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n{val}\r\n'
        ).encode()
    body += f"--{boundary}--\r\n".encode()
    req = urllib.request.Request(
        server + "/generate",
        data=body,
        headers={"Content-Type": f"multipart/form-data; boundary={boundary}"},
    )
    resp = urllib.request.urlopen(req, timeout=30)
    html = resp.read().decode()
    assert resp.headers.get("X-Device-Count") == "1"
    assert 'data-report-id="abc-123"' in html
    assert "vs" in html  # the virtual server made it into the report


@pytest.mark.parametrize(
    ("route", "headers", "body", "status"),
    [
        ("/version", {"Host": "outside.test"}, None, 400),
        ("/version", {"Origin": "http://outside.test"}, None, 400),
        (
            "/version",
            {"Host": "report.test", "Origin": "https://report.test"},
            None,
            200,
        ),
        ("/unknown", {"Host": "outside.test"}, b"bad", 404),
        ("/probe", {"Content-Length": "-1"}, b"", 400),
        ("/probe", {"Content-Type": "multipart/form-data; boundary=BND"}, b"bad", 400),
        (
            "/probe",
            {"Content-Type": "multipart/form-data; boundary=BND"},
            b"--BND--\r\n",
            200,
        ),
    ],
)
def test_request_validation(server, route, headers, body, status):
    req = urllib.request.Request(server + route, data=body, headers=headers)
    if status == 200:
        with urllib.request.urlopen(req, timeout=10) as response:
            assert response.status == status
    else:
        with pytest.raises(urllib.error.HTTPError) as error:
            urllib.request.urlopen(req, timeout=10)
        assert error.value.code == status


def test_only_multipart_delimiter_lines_split_binary_upload():
    data = b"\x00abc--BND\r\n--BNDX\r\n\xff\r\n"
    body = (
        b'--BND\r\nContent-Disposition: form-data; name="files"; '
        b'filename="a;b.ucs"\r\n\r\n' + data + b"\r\n--BND--\r\n"
    )
    (part,) = web._parse_multipart(body, 'multipart/form-data; boundary="BND"')
    assert part.filename == "a;b.ucs"
    assert part.data == data


@pytest.mark.skipif(
    sys.platform == "win32", reason="SIGTERM is a POSIX shutdown signal"
)
def test_sigterm_stops_the_server():
    with subprocess.Popen(
        [sys.executable, "-m", "f5report.web", "--port", "0"],
        stdout=subprocess.PIPE,
        text=True,
    ) as server:
        try:
            assert server.stdout is not None
            announcement = server.stdout.readline()
            url = announcement.split()[4]
            assert _get(url + "/version").strip()
            server.send_signal(signal.SIGTERM)
            assert server.wait(timeout=10) == 0
        finally:
            if server.poll() is None:
                server.kill()


def test_uploads_with_colliding_sanitised_names_stay_distinct():
    """Two filenames that sanitise to one basename must not overwrite each
    other: the report would lose a device and show another twice."""
    parts = [
        web.Part("files", "prod east.ucs", b"ltm virtual /Common/east { }\n"),
        web.Part("files", "prod_east.ucs", b"ltm virtual /Common/west { }\n"),
    ]
    sources, tmp = web._Handler._sources_from_parts(parts, "")
    try:
        assert len({uri for uri, _ in sources}) == 2
        # The basename still has to survive the spill — `_device_name` falls
        # back to it, and the engine reads the extension to spot a UCS.
        assert [os.path.basename(uri) for uri, _ in sources] == [
            "prod_east.ucs",
            "prod_east.ucs",
        ]
        assert "/Common/east" in sources[0][1]
        assert "/Common/west" in sources[1][1]
    finally:
        web._rmtree(tmp)
