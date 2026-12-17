#!/usr/bin/env python3
import json, os, sys, shutil, tempfile
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
from part1_replay import probe, rows, native, PROFILES

R = Path(__file__).resolve().parent / "fx" / "part1"
Q = R
CASES = {
    "original-report": (R / "original-report.tcl", [("{ helper }", 1)]),
    "renamed-target": (Q / "qualified-command-move-control.tcl", [("{builtin_format %d 7}", 1), ("[builtin_format %b 5]", 1)]),
    "plain-proc": (R / "deleted-local-proc.tcl", [("{helper}", 1)]),
    "revived-target": (R / "rename-target-lifetime.tcl", [("{builtin_format %d 7}", 1), ("[builtin_format %b 9]", 1)]),
    "alias-retirement": (R / "alias-retirement.tcl", [("[forwarded live]", 1), ("{forwarded retired}", 1), ("[forwarded revived]", 1)]),
    "class-retirement": (R / "class-retirement.tcl", [("{::Sample new}", 1)]),
    "conditional-retirement": (R / "conditional-retirement.tcl", [("[helper]", 1)]),
    "rename-chain": (R / "rename-chain-control.tcl", [("[::saved before]", 1), ("[::current moved]", 1), ("{::saved gone}", 1), ("{::current retired}", 1)]),
    "bare-proc-gap": (R / "bare-proc.tcl", [("{helper}", 1), ("[helper]", 2)]),
    "bare-alias-gap": (R / "bare-alias.tcl", [("{forwarded retired}", 1), ("[forwarded revived]", 1)]),
    "bare-class-gap": (R / "bare-class.tcl", [("{Sample new}", 1), ("[Sample new]", 1)]),
    "bare-rename-chain": (R / "bare-chain.tcl", [("[saved before]", 1), ("[current moved]", 1), ("{saved gone}", 1), ("{current retired}", 1)]),
}

def main(out):
    result = []
    for case, (fixture, cursors) in CASES.items():
        for prof in os.environ.get("ONLY_PROFILES", " ".join(PROFILES)).split():
            with tempfile.TemporaryDirectory() as tmp:
                work = Path(tmp); target = work / fixture.name
                shutil.copy(fixture, target)
                (work / ".tcl-lsp.ini").write_text(f"[project]\ndialect = {prof}\n")
                cli = rows(probe("diag", str(target), "--json", "--require-fresh", "--show-suppressed", "--dialect", prof))
                lsp = rows(probe("lsp", "diagnostics", str(target), "--json", "--require-fresh", "--settle"))
                nav = []
                for needle, nth in cursors:
                    d = probe("lsp", "definition", str(target), "--json", "--require-fresh", "--at", needle, "--nth", str(nth), "--offset", "3")
                    h = probe("lsp", "hover", str(target), "--json", "--require-fresh", "--at", needle, "--nth", str(nth), "--offset", "3")
                    nav.append({"needle": needle, "definition": d["result"], "hover": h["result"]})
                row = {"case": case, "profile": prof, "cli": cli, "lsp": lsp, "agree": cli == lsp, "navigation": nav}
                result.append(row)
                defs = [(n["needle"], (n["definition"] or {}).get("count", 0)) for n in nav]
                print(case, prof, "agree" if cli == lsp else "DIFFER", [r for r in cli if r[0] == "W123"], defs, flush=True)
        result.append({"case": case, "native": native(fixture)}) if os.environ.get("NATIVE","1")=="1" else None
    Path(out).write_text(json.dumps(result, indent=1))

main(sys.argv[1])
