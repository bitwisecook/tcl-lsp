import sys, os, json, time
sys.path.insert(0, "/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client as lc
from pathlib import Path
kind, lay, line, col = sys.argv[1], Path(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
BIN = {"fixed": "/home/user/rc2/target/debug", "base": "/home/user/rc/target/debug"}[kind]
ws = lay/"w"; os.environ["HOME"] = str(lay/"h")
c = lc.LspClient(str(ws), [BIN+"/tcl-lsp-server"]); c.start(); lc.initialize(c)
t = (ws/"main.tcl").read_text(); uri = (ws/"main.tcl").as_uri()
c.send_notification("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "tcl", "version": 1, "text": t}})
time.sleep(1.5)
for i in range(2):
    a = c.send_request("workspace/executeCommand", {"command": "tcl-lsp.generateIssueReport", "arguments": [{"uri": uri, "position": {"line": line, "character": col}}]}, timeout=60)
json.dump(a, sys.stdout, indent=1, ensure_ascii=False); c.shutdown()
