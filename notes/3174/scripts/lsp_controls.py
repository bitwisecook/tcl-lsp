#!/usr/bin/env python3
"""Fresh-server replay: documentSymbol, definition and references at every
class and method symbol, compared across binaries.

usage: lsp_controls.py CPU OUT.json BIN_A BIN_B -- FILE...
"""
import json
import os
import sys
import tempfile

sys.path.insert(0, "/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client as L  # noqa: E402

cpu, out = sys.argv[1], sys.argv[2]
sep = sys.argv.index("--")
bins, files = sys.argv[3:sep], sys.argv[sep + 1:]


def flat(xs, acc, parent=""):
    for x in xs or []:
        acc.append((x.get("kind"), parent, x["name"], x["selectionRange"]["start"]["line"], x["selectionRange"]["start"]["character"]))
        flat(x.get("children"), acc, x["name"])
    return acc


def locs(r):
    r = r if isinstance(r, list) else [r] if r else []
    return sorted((x["range"]["start"]["line"], x["range"]["start"]["character"]) for x in r)


def probe(bin_dir, path):
    root = tempfile.mkdtemp(prefix="lspc-", dir="/tmp/claude-0/s/013768028653/scratchpad")
    c = L.LspClient(root, ["taskset", "-c", cpu, f"{bin_dir}/tcl-lsp-server"])
    c.start()
    L.initialize(c)
    c.wait_for_workspace_scan(120)
    uri, _ = L.open_document(c, path)
    c.wait_for_diagnostics(uri, 600, first=True)
    syms = flat(c.send_request("textDocument/documentSymbol", {"textDocument": {"uri": uri}}, timeout=600), [])
    nav = {}
    for kind, _parent, _name, line, col in syms:
        if kind in (5, 6):
            td = {"textDocument": {"uri": uri}, "position": {"line": line, "character": col}}
            d = c.send_request("textDocument/definition", td, timeout=600)
            r = c.send_request("textDocument/references", {**td, "context": {"includeDeclaration": True}}, timeout=600)
            nav[f"{line}:{col}"] = [locs(d), locs(r)]
    pubs = c.diagnostic_publications(uri)
    diags = sorted(
        (x["range"]["start"]["line"], x["range"]["start"]["character"], x.get("code"), x["message"])
        for x in (pubs[-1] if pubs else {}).get("diagnostics", [])
    )
    alive = c.process.poll() is None
    if not alive:
        print("SERVER EXITED", c.process.returncode, "\n".join(c.get_stderr_lines()[-20:]), flush=True)
    c.process.kill()
    c.process.wait()
    return {"alive": alive,
        "classes": sum(1 for s in syms if s[0] == 5),
        "methods": sum(1 for s in syms if s[0] == 6),
        "symbols": syms, "nav": nav, "diags": diags,
    }


rows = {}
for path in files:
    res = {os.path.basename(b): probe(b, path) for b in bins}
    vals = list(res.values())
    same = all(v == vals[0] for v in vals[1:])
    rows[path] = {"same": same, **{k: {"classes": v["classes"], "methods": v["methods"]} for k, v in res.items()}}
    if not same:
        rows[path]["detail"] = res
    print(("SAME" if same else "DIFF"), path, {k: (v["classes"], v["methods"]) for k, v in res.items()}, flush=True)
json.dump(rows, open(out, "w"), indent=1)
print(f"{sum(r['same'] for r in rows.values())}/{len(rows)} identical")
