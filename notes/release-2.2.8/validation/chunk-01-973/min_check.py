#!/usr/bin/env python3
"""Run every fx/min repro on both binaries (CLI+LSP, tcl8.6 and tcl9.1) and tclsh 8.6/9.1; write results/min-results.json
and print a compact report.  Positions: CLI line1:col1 (1-based); LSP nav lines printed 1-based (line1)."""
import json, subprocess, sys, tempfile, re
from pathlib import Path
from core import *

NAV = {  # fixture -> [(file, line1, token, nth)]
 "m01_import_call_before_rename": [("m01_import_call_before_rename.tcl", 3, "dst::p", 1)],
 "m02_failed_rename_in_catch_onto_existing": [("m02_failed_rename_in_catch_onto_existing.tcl", 4, "a", 1)],
 "m03_rename_to_self_in_catch": [("m03_rename_to_self_in_catch.tcl", 3, "a", 1)],
 "m04_class_deleted_hover_refs": [("m04_class_deleted_hover_refs.tcl", 2, "Sample", 1), ("m04_class_deleted_hover_refs.tcl", 4, "Sample", 1)],
 "m05_alias_renamed_hover": [("m05_alias_renamed_hover.tcl", 3, "h", 1), ("m05_alias_renamed_hover.tcl", 5, "h", 1)],
 "m06_move_into_namespace": [("m06_move_into_namespace.tcl", 4, "h", 1)],
 "m07_rename_in_cmdsubst": [("m07_rename_in_cmdsubst.tcl", 3, "a", 1), ("m07_rename_in_cmdsubst.tcl", 4, "b", 1)],
 "m16_imported_unqualified": [("m16_imported_unqualified.tcl", 3, "p", 1)],
 "m21_cross_doc": [("c.tcl", 2, "helper", 1)],
 "m24_namespace_path_deleted": [("m24_namespace_path_deleted.tcl", 4, "h", 1)],
 "m23_refs_omit_first_decl_redefined": [("m23_refs_omit_first_decl_redefined.tcl", 2, "h", 1), ("m23_refs_omit_first_decl_redefined.tcl", 5, "h", 1)],
}
SRC = HERE / "fx/min"

def items():
    for p in sorted(SRC.iterdir()):
        if p.is_file(): yield p.stem, {p.name: p.read_text()}, [p.name]
        else:
            fs = {q.name: q.read_text() for q in sorted(p.iterdir())}
            yield p.name, fs, sorted(fs)

def run(name, files, order, prof, b):
    tcl_bin, server = BINS[b]
    with tempfile.TemporaryDirectory(dir=str(SCR)) as tmp:
        root = Path(tmp) / "w"
        paths = workspace(files, prof, root)
        by = {p.name: p for p in paths}
        cli = run_cli(tcl_bin, [by[n] for n in order], prof, root)
        navs = []
        for i, (f, line1, tok, nth) in enumerate(NAV.get(name, [])):
            text = files[f].split("\n")[line1 - 1]
            pos = -1
            for _ in range(nth): pos = text.index(tok, pos + 1)
            navs.append({"id": f"{f}:{line1}:{tok}", "file": f, "line0": line1 - 1, "col0": pos + (len(tok) // 2 if len(tok) > 1 else 0)})
        l = run_lsp(server, root, [by[n] for n in order], navs)
    return {"cli": [d for d in cli if d["code"] in ("W123", "W128")],
            "lsp": [d for fs in l["diags"].values() for d in fs if d["code"] in ("W123", "W128")], "nav": l["nav"]}

def native(prof, name, order):
    out = {}
    for p in ("tcl8.6", "tcl9.1"):
        files = [str((SRC / name / n) if (SRC / name).is_dir() else (SRC / n)) for n in order]
        r = subprocess.run([str(TCLSH[p]), str(HERE / "native.tcl"), *files], capture_output=True, text=True)
        out[p] = r.stdout.strip().splitlines()
    return out

if __name__ == "__main__":
    only = sys.argv[1] if len(sys.argv) > 1 else ""
    rp = HERE / "results/min-results.json"
    res = json.loads(rp.read_text()) if rp.exists() else {}
    for name, files, order in items():
        if only not in name: continue
        r = {"native": native(None, name, order)}
        for prof in ("tcl8.6", "tcl9.1"):
            for b in ("fixed", "base"):
                r[f"{prof}|{b}"] = run(name, files, order, prof, b)
        res[name] = r
        print("=====", name)
        for l in files and order: pass
        for p, lines in r["native"].items():
            if p == "tcl8.6": print("tclsh8.6:", *lines, sep="\n   ")
            elif lines != r["native"]["tcl8.6"]: print("tclsh9.1 DIFFERS:", *lines, sep="\n   ")
        for b in ("fixed", "base"):
            for prof in ("tcl8.6", "tcl9.1"):
                x = r[f"{prof}|{b}"]
                w = lambda ds: [(d["file"], d["code"], d["line1"], d["col1"]) for d in ds]
                print(f" {b:5} {prof} cli {w(x['cli'])} lsp {w(x['lsp'])}")
            x = r[f"tcl8.6|{b}"]
            for k, v in x["nav"].items():
                print(f"       nav {k}: def {v['definition']} refs {v['references']} hover {'yes' if v['hover'] else None}")
    Path(HERE / "results/min-results.json").write_text(json.dumps(res, indent=1))
