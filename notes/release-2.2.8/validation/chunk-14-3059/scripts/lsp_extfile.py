import sys, os, json, time
sys.path.insert(0, "/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client as lc
from pathlib import Path
kind, lay = sys.argv[1], Path(sys.argv[2])
BIN = {"fixed": "/home/user/rc2/target/debug", "base": "/home/user/rc/target/debug"}[kind]
ws = lay/"w"; os.environ["HOME"] = str(lay/"h")
c = lc.LspClient(str(ws), [BIN+"/tcl-lsp-server"]); c.start(); lc.initialize(c)
ext = lay/"ext"/"src.tcl"; t = ext.read_text(); uri = ext.as_uri()
c.send_notification("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "tcl", "version": 1, "text": t}})
time.sleep(1.5)
try:
    a = c.send_request("workspace/executeCommand", {"command": "tcl-lsp.generateIssueReport", "arguments": [{"uri": uri, "position": {"line": 0, "character": 6}}]}, timeout=60)
except Exception as e:
    a = {"error": str(e)}
json.dump(a, sys.stdout, indent=1, ensure_ascii=False); c.shutdown()
