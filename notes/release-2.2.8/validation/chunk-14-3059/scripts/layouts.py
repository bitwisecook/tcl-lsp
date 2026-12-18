#!/usr/bin/env python3
"""Build #3059 adversarial layouts, run `tcl report` (fixed + base), scan for leaks.
usage: layouts.py OUTDIR   (OUTDIR is scratch; raw outputs kept there)"""
import os, sys, json, re, subprocess, shutil
from pathlib import Path

OUT = Path(sys.argv[1]).resolve()
BINS = {"fixed": "/home/user/rc2/target/debug", "base": "/home/user/rc/target/debug"}
REAL_HOME = os.path.expanduser("~")
USER = os.environ.get("USER") or "root"
HOST = subprocess.run(["hostname"], capture_output=True, text=True).stdout.strip()

def w(p, text):
    p = Path(p); p.parent.mkdir(parents=True, exist_ok=True); p.write_text(text); return p

def populate(ext, tag):
    """ext: real directory that is the library root. Creates index + pkg + src + ns files."""
    w(ext/"lib"/"out.tcl", "proc outproc {} { return out }\n")
    subprocess.run(["tclsh8.6"], input="auto_mkindex . out.tcl\n", text=True, cwd=ext/"lib", check=True)
    w(ext/"lib"/"pk"/"pkgIndex.tcl", "package ifneeded pk 1.0 [list source [file join $dir pk.tcl]]\n")
    w(ext/"lib"/"pk"/"pk.tcl", "package provide pk 1.0\nproc pkproc {a b} { return $a }\n")
    w(ext/"src.tcl", "proc srcproc {a b} { return $a }\nnamespace eval nsx { proc nsproc {a b} { return $a }\n namespace export nsproc }\nset unused_ext 1\n")

MAIN = """lappend auto_path {LIB}
package require pk 1.0
source {SRC}
namespace import ::nsx::nsproc
puts [outproc]
pkproc 1
srcproc 2
nsproc 3
"""
# (label, line, token) -> 1-based line:col of the token
TOKENS = [("def-outproc", 5, "outproc"), ("ref-srcproc", 7, "srcproc"), ("ref-pkproc", 6, "pkproc"),
          ("ref-nsproc", 8, "nsproc"), ("import-line", 4, "nsproc"), ("pkg-require", 2, "pk"),
          ("source-word", 3, "source"), ("hover-puts", 5, "puts")]

def run(kind, cwd, home, args, outfile):
    env = {"PATH": os.environ["PATH"], "HOME": str(home)}
    r = subprocess.run([BINS[kind]+"/tcl", "report"] + args + ["-o", str(outfile)], cwd=cwd, env=env,
                       capture_output=True, text=True)
    return r.returncode, r.stderr

def replay(kind, cwd, home, rep):
    env = {"PATH": os.environ["PATH"], "HOME": str(home)}
    r = subprocess.run([BINS[kind]+"/tcl", "report", "--replay", str(rep)], cwd=cwd, env=env, capture_output=True, text=True)
    return r.returncode, (r.stdout+r.stderr).strip()

def extract_bundle(md):
    m = re.findall(r"## Bundle\n\n`{3,}json\n(.*?)\n`{3,}", md, re.S)
    return json.loads(m[-1]) if m else None

def strings(v, key="", path=""):
    if isinstance(v, str): yield path, key, v
    elif isinstance(v, list):
        for i, x in enumerate(v): yield from strings(x, key, f"{path}[{i}]")
    elif isinstance(v, dict):
        for k, x in v.items(): yield from strings(x, k, f"{path}.{k}")

def scan(md, needles):
    """Return list of (where, matched needle, line). Verbatim source (bundle text/written, Files section) is skipped
    but counted separately as 'verbatim'."""
    leaks, verb = [], []
    b = extract_bundle(md)
    if b:
        for p, k, s in strings(b):
            for n in needles:
                if re.search(n, s):
                    (verb if k in ("text", "written") else leaks).append(("bundle"+p, n, s[:300]))
    # markdown sections (outside Bundle and Files)
    parts = re.split(r"(?m)^## ", md)
    for part in parts:
        head = part.split("\n", 1)[0]
        if head.startswith("Bundle"): continue
        if head.startswith("Files"):
            for n in needles:
                for ln in part.splitlines():
                    if re.search(n, ln): verb.append(("md:Files", n, ln[:300]))
            continue
        for ln in part.splitlines():
            for n in needles:
                if re.search(n, ln): leaks.append(("md:"+head, n, ln[:300]))
    return leaks, verb

def main():
    if OUT.exists(): shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    results = {}
    L = OUT/"L"
    layouts = {}
    def mk(name, ws_in_home=False):
        base = L/name; home = base/"h"; home.mkdir(parents=True, exist_ok=True)
        ws = (home/"w") if ws_in_home else (base/"w"); ws.mkdir(parents=True, exist_ok=True)
        return base, home, ws
    # name -> (base, home, ws, ext-real-dir, lib-spelling, src-spelling, extra-fn)
    specs = []
    # A outside both
    b,h,ws = mk("A-outside"); e = b/"ext"; populate(e,"A"); specs.append(("A-outside",b,h,ws,e,f"{e}/lib",f"{e}/src.tcl"))
    # A2 in /opt
    opt = Path("/opt/tcl3059-ext")
    if opt.exists(): shutil.rmtree(opt)
    b,h,ws = mk("A2-opt"); populate(opt,"A2"); specs.append(("A2-opt",b,h,ws,opt,f"{opt}/lib",f"{opt}/src.tcl"))
    # B1 inside home, workspace not in home
    b,h,ws = mk("B1-home-ws-outside-home"); e = h/"mylib"; populate(e,"B1"); specs.append(("B1-home-not-ws",b,h,ws,e,f"{e}/lib",f"{e}/src.tcl"))
    # B2 inside home, workspace in home
    b,h,ws = mk("B2-ws-in-home", True); e = h/"mylib"; populate(e,"B2"); specs.append(("B2-home-ws-in-home",b,h,ws,e,f"{e}/lib",f"{e}/src.tcl"))
    # C inside workspace
    b,h,ws = mk("C-inside"); e = ws/"vendor"; populate(e,"C"); specs.append(("C-inside-ws",b,h,ws,e,f"{e}/lib",f"{e}/src.tcl"))
    # D1: workspace symlink -> outside
    b,h,ws = mk("D1-symlink-in-ws-to-outside"); e = b/"ext"; populate(e,"D1"); os.symlink(e, ws/"link")
    specs.append(("D1-ws-symlink-to-outside",b,h,ws,e,f"{ws}/link/lib",f"{ws}/link/src.tcl"))
    # D2: outside symlink -> workspace dir
    b,h,ws = mk("D2-symlink-outside-to-ws"); populate(ws/"vendor","D2"); os.symlink(ws/"vendor", b/"viaLink")
    specs.append(("D2-outside-symlink-to-ws",b,h,ws,ws/"vendor",f"{b}/viaLink/lib",f"{b}/viaLink/src.tcl"))
    # D3: home symlink -> outside
    b,h,ws = mk("D3-home-symlink-to-outside"); e = b/"ext"; populate(e,"D3"); os.symlink(e, h/"hlink")
    specs.append(("D3-home-symlink-to-outside",b,h,ws,e,f"{h}/hlink/lib",f"{h}/hlink/src.tcl"))
    # E spaces / unicode / %20 / ..
    for nm, dn in [("E1-spaces","my lib dir"),("E2-unicode","lib-\u00fcn\u00ee\u00e7\u00f6d\u00e9-\u6f22\u5b57"),("E3-pct20","a%20b"),("E4-pct-misc","100%25 x%2Fy")]:
        b,h,ws = mk(nm); e = b/dn; populate(e,nm); specs.append((nm,b,h,ws,e,f"{e}/lib",f"{e}/src.tcl"))
    b,h,ws = mk("E5-dotdot"); e = b/"ext"; populate(e,"E5"); (b/"x").mkdir()
    specs.append(("E5-dotdot",b,h,ws,e,f"{b}/x/../ext/lib",f"{b}/ext/../x/../ext/src.tcl"))
    b,h,ws = mk("E6-relative-dotdot"); e = b/"ext"; populate(e,"E6")
    specs.append(("E6-relative-dotdot",b,h,ws,e,"../ext/lib","../ext/src.tcl"))
    b,h,ws = mk("E7-trailing-slash"); e = b/"ext"; populate(e,"E7")
    specs.append(("E7-trailing-slash",b,h,ws,e,f"{e}/lib/",f"{e}/src.tcl"))
    b,h,ws = mk("E8-double-slash"); e = b/"ext"; populate(e,"E8")
    specs.append(("E8-double-slash",b,h,ws,e,f"{e}//lib//",f"{e}//src.tcl"))
    b,h,ws = mk("E9-tilde"); e = h/"mylib"; populate(e,"E9")
    specs.append(("E9-tilde-spelling",b,h,ws,e,"~/mylib/lib","~/mylib/src.tcl"))
    b,h,ws = mk("E10-hash-q"); e = b/"ext#frag?q"; populate(e,"E10")
    specs.append(("E10-hash-question",b,h,ws,e,f"{e}/lib",f"{e}/src.tcl"))
    for name,b,h,ws,e,lib,src in specs:
        write_main(ws, lib, src)
        layouts[name] = (b,h,ws,e)
    # F windows/unc style (nothing exists; paths in source/auto_path)
    b,h,ws = mk("F-windows"); 
    w(ws/"main.tcl", "lappend auto_path {C:/Users/jdoe/tcllib}\nlappend auto_path {//corp-fs01/share/libs}\nlappend auto_path {\\\\\\\\corp-fs01\\\\share\\\\libs2}\nsource {C:/Users/jdoe/src.tcl}\nsource {//corp-fs01/share/x.tcl}\nsource {file:///C:/Users/jdoe/y.tcl}\npackage require win 1.0\nwinproc 1\n")
    layouts["F-windows"] = (b,h,ws,None)
    # G multiple distinct external dirs, with same file name
    b,h,ws = mk("G-multi"); e1=b/"ext1"; e2=b/"ext2"; populate(e1,"G1"); populate(e2,"G2")
    w(ws/"main.tcl", f"lappend auto_path {{{e1}/lib}}\nlappend auto_path {{{e2}/lib}}\nsource {{{e1}/src.tcl}}\nsource {{{e2}/src.tcl}}\nputs [outproc]\nsrcproc 1 2\n")
    layouts["G-multi"] = (b,h,ws,None)
    # H same dir reached twice (direct + symlink + ..)
    b,h,ws = mk("H-twice"); e=b/"ext"; populate(e,"H"); os.symlink(e,b/"alias"); (b/"d").mkdir()
    w(ws/"main.tcl", f"lappend auto_path {{{e}/lib}}\nlappend auto_path {{{b}/alias/lib}}\nlappend auto_path {{{b}/d/../ext/lib}}\nsource {{{e}/src.tcl}}\nsource {{{b}/alias/src.tcl}}\nsource {{{b}/d/../ext/src.tcl}}\nputs [outproc]\nsrcproc 1 2\n")
    layouts["H-twice"] = (b,h,ws,None)
    # I file both external and tclIndex source: src.tcl is itself in tclIndex
    b,h,ws = mk("I-index-source"); e=b/"ext"; populate(e,"I")
    w(e/"lib"/"out.tcl", "proc outproc {} { return out }\nproc outproc2 {} { return 2 }\n")
    subprocess.run(["tclsh8.6"], input="auto_mkindex . out.tcl\n", text=True, cwd=e/"lib", check=True)
    w(ws/"main.tcl", f"lappend auto_path {{{e}/lib}}\nsource {{{e}/lib/out.tcl}}\nputs [outproc]\nputs [outproc2]\n")
    layouts["I-index-source"] = (b,h,ws,None)
    # J: workspace-internal control (relative paths)
    b,h,ws = mk("J-internal-control"); populate(ws/"vendor","J"); w(ws/"main.tcl", MAIN.replace("{LIB}", "{vendor/lib}").replace("{SRC}","{vendor/src.tcl}"))
    layouts["J-internal-relative"] = (b,h,ws,None)

    summary = {}
    from concurrent.futures import ThreadPoolExecutor
    def job(name):
        b,h,ws,e = layouts[name]
        mainp = ws/"main.tcl"
        text = mainp.read_text().splitlines()
        reqs = []
        for lab, ln, tok in TOKENS:
            if ln-1 < len(text) and tok in text[ln-1] and name[0] not in "FGHI":
                reqs.append((lab, f"main.tcl:{ln}:{text[ln-1].index(tok)+1}"))
        if name[0] in "FGHI":
            for i,l in enumerate(text):
                for m in re.finditer(r"\b(outproc2?|srcproc|winproc|source|puts)\b", l):
                    reqs.append((f"L{i+1}-{m.group(1)}", f"main.tcl:{i+1}:{m.start()+1}"))
        reqs.append(("nopos", "main.tcl"))
        if e is not None:
            reqs.append(("ON-EXTERNAL-FILE-def", f"{e}/src.tcl:1:7"))
            reqs.append(("ON-EXTERNAL-FILE-nopos", f"{e}/src.tcl"))
        needles = [re.escape(str(b)), "file://", re.escape(str(h)), re.escape(REAL_HOME)+r"(?!/tmp)", r"\b"+USER+r"\b", r"\b"+re.escape(HOST)+r"\b", re.escape("/opt/tcl3059")]
        if name.startswith("F"): needles += [r"jdoe", r"corp-fs01", r"C:"]
        res = {}
        for kind in ("fixed","base"):
            for lab, arg in reqs:
                core = lab in ("def-outproc","ref-srcproc","nopos","ON-EXTERNAL-FILE-def") or name[0] in "FGHI" and lab.startswith("L") and lab.split("-")[0] in ("L5","L6","L3","L2")
                if kind == "base" and not core: continue
                rep = OUT/"raw"/name/kind/f"{lab}.md"; rep.parent.mkdir(parents=True, exist_ok=True)
                rc, err = run(kind, ws, h, [arg, "--root", str(ws)], rep)
                if not rep.exists():
                    res[f"{kind}:{lab}"] = {"rc":rc,"err":err[:300]}; continue
                lk, vb = scan(rep.read_text(), needles)
                d = {"rc":rc,"leaks":lk,"verbatim":len(vb)}
                if kind == "fixed" and lab in ("def-outproc","ref-srcproc","L5-outproc","nopos"):
                    d["replay_rc"], d["replay"] = replay(kind, ws, h, rep)
                res[f"{kind}:{lab}"] = d
        (OUT/"json").mkdir(exist_ok=True)
        (OUT/"json"/f"{name}.json").write_text(json.dumps(res, indent=1, ensure_ascii=False))
        return name, res
    with ThreadPoolExecutor(4) as ex:
        for name, res in ex.map(job, list(layouts)): summary[name] = res
    (OUT/"summary.json").write_text(json.dumps(summary, indent=1, ensure_ascii=False))

def write_main(ws, lib, src):
    w(ws/"main.tcl", MAIN.replace("{LIB}", "{"+lib+"}").replace("{SRC}", "{"+src+"}"))

main()
