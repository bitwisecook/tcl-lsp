"""Recount corpus exact matches: refs (old/new capture) x ours (dis dir) x version."""
import importlib.util, re, sys
from pathlib import Path
S = Path("/tmp/claude-0/s/915944574514/scratchpad")
spec = importlib.util.spec_from_file_location("bc", "/home/user/tcl-lsp/.claude/skills/bytecode-compare/bytecode_compare.py")
bc = importlib.util.module_from_spec(spec); spec.loader.exec_module(bc)
names = bc.snippet_names()
def old_refs(v):
    text = (S / "2545" / f"old-{v}.txt").read_text()
    out = {}
    for m in re.finditer(r"^=== (\S+)\.tcl ===\n(.*?)^=== END ===", text, re.S | re.M):
        out[m.group(1)] = m.group(2)
    return out
def new_refs(v):
    d = Path("/home/user/wt2545/tests/bytecode_reference") / v
    return {n: (d / f"{n}.disasm").read_text() for n in names if (d / f"{n}.disasm").exists()}
def norm(t):
    return [bc.normalise_instruction(i) for i in bc.extract_instructions(t)]
ours_dirs = sys.argv[1:] or ["dis-base", "dis-new"]
for v in ["8.5", "8.6", "9.0", "9.1"]:
    refsets = {"old": old_refs(v), "new": new_refs(v)}
    row = [v]
    for rname, refs in refsets.items():
        for od in ours_dirs:
            m = sum(1 for n in names if n in refs and (S / od / f"{n}.{v}.txt").exists()
                    and norm((S / od / f"{n}.{v}.txt").read_text()) == norm(refs[n]))
            row.append(f"refs={rname} ours={od}: {m}/{len(names)}")
    print("  ".join(row))
