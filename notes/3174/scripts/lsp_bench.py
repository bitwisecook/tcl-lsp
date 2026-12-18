#!/usr/bin/env python3
"""Paired, alternating LSP benchmark: fresh pinned server per run.

usage: lsp_bench.py REPS CPU FILE LINE:COL BIN_DIR...
"""
import json
import os
import statistics
import sys
import tempfile
import time

sys.path.insert(0, "/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client as L  # noqa: E402

reps, cpu, path, pos = int(sys.argv[1]), sys.argv[2], os.path.abspath(sys.argv[3]), sys.argv[4]
bins = sys.argv[5:]
line, col = map(int, pos.split(":"))
TICK = os.sysconf("SC_CLK_TCK")


def cpu_s(pid):
    with open(f"/proc/{pid}/stat") as fh:
        f = fh.read().rsplit(")", 1)[1].split()
    return (int(f[11]) + int(f[12])) / TICK


def wait_idle(pid, quiet=1.5, limit=600):
    last, since, t0 = cpu_s(pid), time.monotonic(), time.monotonic()
    while time.monotonic() - t0 < limit:
        time.sleep(0.25)
        now = cpu_s(pid)
        if now - last > 0.02:
            last, since = now, time.monotonic()
        elif time.monotonic() - since >= quiet:
            return now
    return cpu_s(pid)


def locs(r):
    return sorted((x["uri"].rsplit("/", 1)[-1], x["range"]["start"]["line"], x["range"]["start"]["character"]) for x in (r or []))


def one(bin_dir):
    root = tempfile.mkdtemp(prefix="lspb-", dir="/tmp/claude-0/s/013768028653/scratchpad")
    c = L.LspClient(root, ["taskset", "-c", cpu, f"{bin_dir}/tcl-lsp-server"])
    c.start()
    L.initialize(c)
    c.wait_for_workspace_scan(120)
    pid = c.process.pid
    td = {"textDocument": None, "position": {"line": line, "character": col}}
    t = time.monotonic()
    uri, _ = L.open_document(c, path)
    td["textDocument"] = {"uri": uri}
    c.wait_for_diagnostics(uri, 600, first=True)
    out = {"first_diag": time.monotonic() - t}
    t = time.monotonic()
    d = c.send_request("textDocument/definition", td, timeout=600)
    out["def_early"] = time.monotonic() - t
    t = time.monotonic()
    r = c.send_request("textDocument/references", {**td, "context": {"includeDeclaration": True}}, timeout=600)
    out["refs_early"] = time.monotonic() - t
    out["cpu_settled"] = wait_idle(pid)
    out["settled_wall"] = time.monotonic() - (t - out["first_diag"] - out["def_early"])
    t = time.monotonic()
    d2 = c.send_request("textDocument/definition", td, timeout=600)
    out["def_settled"] = time.monotonic() - t
    t = time.monotonic()
    r2 = c.send_request("textDocument/references", {**td, "context": {"includeDeclaration": True}}, timeout=600)
    out["refs_settled"] = time.monotonic() - t
    t = time.monotonic()
    s = c.send_request("textDocument/documentSymbol", {"textDocument": {"uri": uri}}, timeout=600)
    out["docsym"] = time.monotonic() - t
    pubs = c.diagnostic_publications(uri)
    out["diags"] = len((pubs[-1] if pubs else {}).get("diagnostics", []))
    kinds = {}
    def walk(xs):
        for x in xs or []:
            kinds[x.get("kind")] = kinds.get(x.get("kind"), 0) + 1
            walk(x.get("children"))
    walk(s)
    out["classes"], out["methods"] = kinds.get(5, 0), kinds.get(6, 0)
    out["result"] = json.dumps([locs(d if isinstance(d, list) else [d] if d else []), locs(r), locs(r2), len(json.dumps(s))])
    c.process.kill()
    c.process.wait()
    return out


res = {b: [] for b in bins}
for i in range(reps):
    for b in (bins if i % 2 == 0 else list(reversed(bins))):
        o = one(b)
        res[b].append(o)
        print(i, os.path.basename(b), {k: (round(v, 2) if isinstance(v, float) else v) for k, v in o.items() if k != "result"}, flush=True)
print("\nmedian [min..max]")
for b, rs in res.items():
    keys = [k for k in rs[0] if k not in ("result", "diags", "settled_wall", "classes", "methods")]
    row = "  ".join(f"{k} {statistics.median(x[k] for x in rs):.2f} [{min(x[k] for x in rs):.2f}..{max(x[k] for x in rs):.2f}]" for k in keys)
    print(os.path.basename(b), f"diags {rs[0]['diags']} classes {rs[0]['classes']} methods {rs[0]['methods']}", row)
    print("  results identical across reps:", len({x["result"] for x in rs}) == 1, rs[0]["result"][:300])
