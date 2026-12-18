#!/usr/bin/env python3
"""Settled LSP diagnostics for many files in one server session.
usage: lsp_batch.py BIN_DIR DIALECT OUT.json FILE...   (positions 0-based as sent by server)"""
import sys, json, time, os, importlib.util
sp = importlib.util.spec_from_file_location("lc", "/home/user/tcl-lsp/.claude/skills/lsp-client/lsp_client.py")
lc = importlib.util.module_from_spec(sp); sp.loader.exec_module(lc)
rcdir, dialect, out, *files = sys.argv[1:]
wd = os.path.dirname(os.path.abspath(files[0]))
c = lc.LspClient(wd, [rcdir + "/target/debug/tcl-lsp-server"])
c.start(); lc.initialize(c)
c.send_notification("workspace/didChangeConfiguration", {"settings": {"tclLsp": {"dialect": dialect}}})
try: c.wait_for_workspace_scan(120)
except Exception as e: print("scan", e, file=sys.stderr)
uris = {}
for f in files:
    u, _ = lc.open_document(c, f); uris[u] = f
    time.sleep(0.05)
last = -1; stable = 0; t0 = time.monotonic()
while time.monotonic() - t0 < 100:
    n = len(c.diagnostic_publications())
    have = all(c.diagnostic_publications(u) for u in uris)
    if n == last and have:
        stable += 1
        if stable >= 30: break   # ~3s no change
    else: stable = 0
    last = n; time.sleep(0.1)
res = {}
for u, f in uris.items():
    p = c.diagnostic_publications(u)
    res[f] = None if not p else sorted((d.get("code"), d["range"]["start"]["line"], d["range"]["start"]["character"]) for d in p[-1]["diagnostics"])
json.dump(res, open(out, "w"), indent=1)
c.shutdown()
