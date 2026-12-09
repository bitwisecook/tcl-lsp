"""Time when a didOpen sent during the held startup reload is applied."""
import os, sys, time
from pathlib import Path
sys.path.insert(0, "/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client  # noqa: E402
BIN, WS, MODE = sys.argv[1], Path(sys.argv[2]).resolve(), sys.argv[3]
os.environ["TCL_LSP_TEST_STARTUP_RELOAD_HOLD_MS"] = "3000"
c = lsp_client.LspClient(str(WS), [BIN]); c.start()
t0 = time.monotonic()
lsp_client.initialize(c)
def held():
    with c._lock:
        return any("holding its snapshot" in str(n.get("params", {}).get("message", "")) for n in c._notifications)
if MODE == "after-held":
    while not held(): time.sleep(0.02)
print(f"{time.monotonic()-t0:5.2f}s held={held()} opening early.brp")
p = WS / "early.brp"
c.send_notification("textDocument/didOpen", {"textDocument": {"uri": p.as_uri(), "languageId": "tcl", "version": 1, "text": p.read_text()}})
for _ in range(4):
    eff = c.send_request("workspace/executeCommand", {"command": "tcl-lsp.getEffectiveConfig", "arguments": [p.as_uri()]})
    print(f"{time.monotonic()-t0:5.2f}s dialect={eff.get('dialect')} packs_loaded={eff.get('spec_packs_loaded')}")
    time.sleep(1.2)
c.send_request("shutdown", None, timeout=5); c.send_notification("exit")
