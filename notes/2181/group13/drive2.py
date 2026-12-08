"""Open some documents before the workspace pack loads and one after; report
each document's effective dialect and its settled diagnostics."""

import sys
import time
from pathlib import Path

sys.path.insert(0, "/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client  # noqa: E402

BIN, WS = sys.argv[1], Path(sys.argv[2]).resolve()
EARLY, LATE = sys.argv[3].split(","), sys.argv[4].split(",")

c = lsp_client.LspClient(str(WS), [BIN])
c.start()
lsp_client.initialize(c)


def open_doc(name, version=1):
    p = WS / name
    c.send_notification(
        "textDocument/didOpen",
        {"textDocument": {"uri": p.as_uri(), "languageId": "tcl", "version": version, "text": p.read_text()}},
    )
    return p.as_uri()


def report(label, uri):
    eff = c.send_request("workspace/executeCommand", {"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]})
    pubs = c.diagnostic_publications(uri)
    last = pubs[-1] if pubs else {}
    rows = [
        f"{d['range']['start']['line']}:{d['range']['start']['character']} {d.get('code')} {d['message'][:60]}"
        for d in last.get("diagnostics", [])
    ]
    print(f"{label:<34} dialect={eff.get('dialect')!s:<9} diag v={last.get('version')} {rows}")


early = {n: open_doc(n) for n in EARLY}  # straight after `initialized`
c.wait_for_workspace_scan(300)
time.sleep(4)
for n, u in early.items():
    report(f"{n} (opened before pack load)", u)
late = {n: open_doc(n) for n in LATE}
time.sleep(4)
for n, u in late.items():
    report(f"{n} (opened after pack load)", u)
# An edit does not re-route the early documents either.
for n, u in early.items():
    text = (WS / n).read_text() + "\n"
    c.send_notification(
        "textDocument/didChange",
        {"textDocument": {"uri": u, "version": 2}, "contentChanges": [{"text": text}]},
    )
time.sleep(4)
for n, u in early.items():
    report(f"{n} (after an edit, v2)", u)
for n, u in early.items():
    c.send_notification("textDocument/didClose", {"textDocument": {"uri": u}})
    open_doc(n, version=3)
time.sleep(4)
for n, u in early.items():
    report(f"{n} (closed and reopened, v3)", u)
c.send_request("shutdown", None, timeout=5)
c.send_notification("exit")
