#!/usr/bin/env python3
"""Drive tcl-lsp.generateIssueReport over LSP for each layout in RUNDIR/L; scan like layouts.py.
usage: lsp_report.py RUNDIR [fixed|base]"""
import sys, os, json, re, subprocess
sys.path.insert(0, "/home/user/tcl-lsp/.claude/skills/lsp-client")
import lsp_client as lc
from pathlib import Path
RUN = Path(sys.argv[1]); kind = sys.argv[2] if len(sys.argv) > 2 else "fixed"
BIN = {"fixed": "/home/user/rc2/target/debug", "base": "/home/user/rc/target/debug"}[kind]
sys.argv = ["x", "/dev/null"]
# reuse scanning helpers without running layouts main()
src = open(Path(__file__).parent/"layouts.py").read().replace("\nmain()\n", "\n")
ns = {}; exec(compile(src.replace("OUT = Path(sys.argv[1]).resolve()", "OUT = Path('/dev/null')"), "layouts", "exec"), ns)
scan, TOKENS = ns["scan"], ns["TOKENS"]
USER = ns["USER"]; HOST = ns["HOST"]; REAL_HOME = ns["REAL_HOME"]
summary = {}
for lay in sorted((RUN/"L").iterdir()):
    ws = lay/"w"
    if not (ws/"main.tcl").exists(): ws = lay/"h"/"w"
    if not (ws/"main.tcl").exists(): continue
    home = lay/"h"
    text = (ws/"main.tcl").read_text(); lines = text.splitlines()
    reqs = [(lab, ln-1, lines[ln-1].index(tok)) for lab, ln, tok in TOKENS
            if ln-1 < len(lines) and tok in lines[ln-1] and lay.name[0] not in "FGHI"]
    if lay.name[0] in "FGHI":
        for i,l in enumerate(lines):
            for m in re.finditer(r"\b(outproc2?|srcproc|winproc|source|puts)\b", l): reqs.append((f"L{i+1}-{m.group(1)}", i, m.start()))
    reqs.append(("nopos", None, None))
    os.environ["HOME"] = str(home)
    cli = lc.LspClient(str(ws), [BIN+"/tcl-lsp-server"]); cli.start()
    lc.initialize(cli)
    uri = Path(ws/"main.tcl").as_uri()
    cli.send_notification("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "tcl", "version": 1, "text": text}})
    import time; time.sleep(1.5)
    needles = [re.escape(str(lay)), "file://", re.escape(str(home)), re.escape(REAL_HOME)+r"(?!/tmp)", r"\b"+USER+r"\b", r"\b"+re.escape(HOST)+r"\b", "/opt/tcl3059"]
    if lay.name.startswith("F"): needles += ["jdoe", "corp-fs01", "C:"]
    for lab, l, c in reqs:
        arg = {"uri": uri}
        if l is not None: arg["position"] = {"line": l, "character": c}
        try:
            ans = cli.send_request("workspace/executeCommand", {"command": "tcl-lsp.generateIssueReport", "arguments": [arg]}, timeout=60)
        except Exception as e:
            summary.setdefault(lay.name, {})[lab] = {"error": str(e)}; continue
        out = RUN/"lsp-raw"/kind/lay.name; out.mkdir(parents=True, exist_ok=True)
        (out/f"{lab}.json").write_text(json.dumps(ans, indent=1, ensure_ascii=False))
        md = ans.get("markdown", "") if isinstance(ans, dict) else ""
        (out/f"{lab}.md").write_text(md)
        lk, vb = scan(md, needles)
        # answer-level fields other than markdown/bundle (e.g. notice, path)
        extra = {k: v for k, v in ans.items() if k not in ("markdown", "bundle")} if isinstance(ans, dict) else {}
        summary.setdefault(lay.name, {})[lab] = {"leaks": lk, "verbatim": len(vb), "extra_keys": list(extra)}
    cli.shutdown()
(RUN/f"lsp-summary-{kind}.json").write_text(json.dumps(summary, indent=1, ensure_ascii=False))
print("done", len(summary))
