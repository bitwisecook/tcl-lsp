"""Settled semantic-token counts through tcl-probe's LspSession (0-based positions)."""
import collections, importlib.util, json, sys
from pathlib import Path

probe_path, target = Path(sys.argv[1]), Path(sys.argv[2])
words = sys.argv[3].split(",") if len(sys.argv) > 3 else ["-body", "-result", "set", "test"]
spec = importlib.util.spec_from_file_location("tcl_probe", probe_path)
tp = importlib.util.module_from_spec(spec); sys.modules["tcl_probe"] = tp; spec.loader.exec_module(tp)
server = tp.find_server_bin(None)
info = tp.binary_info(server, tp.newest_source())
tp.check_fresh([info], True)
with tp.LspSession(target.parent, server) as s:
    uri = s.open(target)
    s.diagnostics_for(uri, timeout=60, settle=True)
    legend = s.init_result["capabilities"]["semanticTokensProvider"]["legend"]["tokenTypes"]
    data = s.request("textDocument/semanticTokens/full", {"textDocument": {"uri": uri}})["data"]
lines = target.read_text(encoding="utf-8").split("\n")
line = col = 0
counts = collections.Counter(); rows = []
for i in range(0, len(data), 5):
    dl, dc, ln, ty = data[i:i + 4]
    line += dl; col = col + dc if dl == 0 else dc
    text = lines[line].encode("utf-16-le")[col * 2:(col + ln) * 2].decode("utf-16-le")
    if text in words:
        counts[(text, legend[ty])] += 1
        rows.append({"line0": line, "col0": col, "word": text, "kind": legend[ty]})
print(json.dumps({"binary": info, "file": str(target), "counts": sorted([[k[0], k[1], v] for k, v in counts.items()]), "tokens": rows}, ensure_ascii=False))
