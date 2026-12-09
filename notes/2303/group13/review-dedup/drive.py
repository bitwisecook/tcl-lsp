"""Drive the server on an installed-link project whose tclLsp.specPacks names the
linked pack; print every diagnostic published for a .tclspec and for main.tcl."""
import sys, time
from pathlib import Path
sys.path.insert(0, "/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client  # noqa: E402

BIN, WS = sys.argv[1], Path(sys.argv[2]).resolve()
SETTINGS = {"specPacks": ["lib/dep-1.0.0/dep.tclspec"]}

def answer(self, method, request_id, params):
    if method == "workspace/configuration":
        n = len((params or {}).get("items", [])) or 1
        result = [SETTINGS for _ in range(n)]
    else:
        result = None
    self._send({"jsonrpc": "2.0", "id": request_id, "result": result})

lsp_client.LspClient._answer_server_request = answer
c = lsp_client.LspClient(str(WS), [BIN])
c.start()
lsp_client.initialize(c)
c.wait_for_workspace_scan(300)
time.sleep(3)
uri, _ = lsp_client.open_document(c, str(WS / "main.tcl"))
time.sleep(6)
loaded = c.send_request("workspace/executeCommand", {"command": "tcl-lsp.getEffectiveConfig", "arguments": [uri]})
packs = [p for p in (loaded.get("spec_packs") or loaded.get("specPacks") or []) ]
print("packs:", [ (p.get("name"), p.get("files") or p.get("path")) for p in packs if isinstance(p, dict)] if packs else "(no pack list in effective config)")
for pub in c.diagnostic_publications():
    u = pub.get("uri", "")
    if u.endswith(".tclspec") or u.endswith("main.tcl"):
        for d in pub.get("diagnostics", []):
            print(u.split("/")[-3:], d["range"]["start"], d.get("code"), d["message"][:110])
c.send_request("shutdown", None, timeout=5)
c.send_notification("exit")
