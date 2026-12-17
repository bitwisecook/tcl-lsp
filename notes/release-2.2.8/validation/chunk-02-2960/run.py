#!/usr/bin/env python3
"""Independent validation of tcl-lsp PR #3075 (issue #2960 / C10), stdlib only.

Writes fx/*.tcl, runs tclsh8.4..9.1, `tcl diag` (via tcl_probe.py) on 5 profiles and
settled LSP on two, classifies W210 against tclsh, writes results.json.
Positions: CLI is 1-based line:col, LSP is 0-based (both labelled in results.json).
"""
import json, os, re, shutil, subprocess, sys, hashlib
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
FX = os.path.join(HERE, "fx")
SCR = "/tmp/claude-0/s/252694261972/scratchpad/v2960"
PROBE = "/home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py"
TCL = "/home/user/rc/target/debug/tcl"
LSP = "/home/user/rc/target/debug/tcl-lsp-server"
BIN = os.path.expanduser("~/.local/bin")
VERS = ["8.4", "8.5", "8.6", "9.0", "9.1"]
LSP_VERS = ["8.4", "9.1"]
AUDIT = "/home/user/audit/notes"
ORIG = [f"{AUDIT}/2576/group6/a0.tcl", f"{AUDIT}/2576/group6/a3.tcl"]
DUP = [f"{AUDIT}/2960/chunk02-product/duplicate-formal/{n}.tcl" for n in ("bound-first", "missing-second")]
LEG = [f"{AUDIT}/2960/chunk02-product/legacy-ci-control/legacy-{n}.tcl" for n in ("a0", "a3")]

H = "proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}\n"
HL = "proc h {} {foreach n {a b} {upvar 1 $n v; set v 1}}\n"
def P(body, pre=""):
    return pre + "proc p {} {\n" + body + "\n}\np\n"
def read(v, extra=""):
    return f"    {extra}puts ${v} ;# TARGET"

# name: (source, target var, expectation note, ambiguous, scope)
# scope: "in" = the shape #3075 claims (literal list handed to a name-list formal) or its neighbours;
#        "out" = literal list written inside the helper body / other shapes not claimed by the PR.
FIX = {}
def add(name, src, var, note, amb=False, scope="in"):
    FIX[name] = dict(src=src, var=var, note=note, ambiguous=amb, scope=scope)

add("f01_foreach_lit_body_listed", P("    h\n" + read("a")), "a", "helper body foreach n {a b} upvar 1 $n; read listed a", scope="out") if False else None
FIX.pop("f01_foreach_lit_body_listed", None)
add("f01_foreach_lit_body_listed", P("    h\n" + read("a"), HL), "a", "literal list inside helper body; read listed a", scope="out")
add("f02_foreach_lit_body_unlisted", P("    h\n" + read("c"), HL), "c", "literal list inside helper body; read unlisted c", scope="out")
add("f03_foreach_pairs_body_listed", P("    h\n" + read("b"), "proc h {} {foreach {n m} {a 1 b 2} {upvar 1 $n v; set v $m}}\n"), "b", "foreach {n m} {a 1 b 2} in helper; read b", scope="out")
add("f04_foreach_pairs_body_unlisted", P("    h\n" + read("c"), "proc h {} {foreach {n m} {a 1 b 2} {upvar 1 $n v; set v $m}}\n"), "c", "same; read c", scope="out")
add("f05_lmap_body_listed", P("    h\n" + read("a"), "proc h {} {lmap n {a b} {upvar 1 $n v; set v 1}}\n"), "a", "lmap (8.6+) in helper body; read a", scope="out")
add("f06_lmap_body_unlisted", P("    h\n" + read("c"), "proc h {} {lmap n {a b} {upvar 1 $n v; set v 1}}\n"), "c", "lmap in helper body; read c", scope="out")
FOR = "proc h {} {set names {a b}; for {set i 0} {$i < 2} {incr i} {upvar 1 [lindex $names $i] v; set v 1}}\n"
add("f07_for_lindex_listed", P("    h\n" + read("b"), FOR), "b", "for + lindex over a literal list; read b", scope="out")
add("f08_for_lindex_unlisted", P("    h\n" + read("c"), FOR), "c", "for + lindex; read c", scope="out")
UPL = "proc h {} {foreach n {a b} {uplevel 1 [list set $n 1]}}\n"
add("f09_uplevel_list_body_listed", P("    h\n" + read("a"), UPL), "a", "uplevel 1 [list set $n 1] over literal list in body; read a", scope="out")
add("f10_uplevel_list_body_unlisted", P("    h\n" + read("c"), UPL), "c", "same; read c", scope="out")
G = "proc h {} {foreach n {g1 g2} {upvar #0 $n v; set v 1}}\n"
add("f11_upvar0_global_with_global", P("    h\n    global g1\n" + read("g1"), G), "g1", "upvar #0 writes global; p does `global g1` then reads", scope="out")
add("f12_upvar0_global_local_read", P("    h\n" + read("g1"), G), "g1", "upvar #0 writes global but p reads a LOCAL g1 (still unset)", scope="out")
add("f13_varlist_listed", P("    set names {a b}\n    h $names\n" + read("a"), H), "a", "list from a variable; read a (must stay silent, no false W210)")
add("f14_varlist_short_unlisted", P("    set names {a}\n    h $names\n" + read("b"), H), "b", "list from variable lacking b; read b (conservative silence acceptable)")
add("f15_colon_name_local_read", P("    h {::gx}\n" + read("gx"), H), "gx", "name ::gx writes the global; local gx still unset")
add("f16_colon_name_qualified_read", P("    h {::gx}\n    puts $::gx ;# TARGET"), "::gx", "name ::gx; read $::gx", scope="in") if False else None
FIX.pop("f16_colon_name_qualified_read", None)
add("f16_colon_name_qualified_read", P("    h {::gx}\n    puts $::gx ;# TARGET", H), "::gx", "name ::gx; read $::gx (qualified; W210 not expected)")
add("f17_array_elem_listed", P("    h {a(x)}\n" + read("a(x)"), H), "a(x)", "name a(x); read $a(x)")
add("f18_array_elem_other", P("    h {a(x)}\n" + read("a(y)"), H), "a(y)", "name a(x); read $a(y) (other element)")
COND = "proc h {l f} {foreach n $l {if {$f} {upvar 1 $n v; set v 1}}}\n"
add("f19_cond_write_off", P("    h {a b} 0\n" + read("a"), COND), "a", "helper writes only if flag; flag 0 -> unset (path-dependent)", amb=True)
add("f20_cond_write_on", P("    h {a b} 1\n" + read("a"), COND), "a", "same; flag 1 -> written (path-dependent)", amb=True)
add("f21_write_then_unset", P("    h {a b}\n" + read("a"), "proc h {l} {foreach n $l {upvar 1 $n v; set v 1; unset v}}\n"), "a", "helper writes then unsets through the alias")
add("f22_two_helpers_listed", P("    h1 {a}\n    h2 {b}\n" + read("b"), H.replace("proc h ", "proc h1 ") + H.replace("proc h ", "proc h2 ")), "b", "two helpers; read b written by the second")
add("f23_two_helpers_unlisted", P("    h1 {a}\n    h2 {b}\n" + read("c"), H.replace("proc h ", "proc h1 ") + H.replace("proc h ", "proc h2 ")), "c", "two helpers; read c")
add("f24_same_helper_twice", P("    h {a}\n    h {b}\n" + read("b"), H), "b", "same helper called twice with different lists; read b")
add("f25_in_catch", P("    catch {h {a b}}\n" + read("a"), H), "a", "helper call inside catch; read a")
add("f26_in_if_false", P("    set c 0\n    if {$c} {h {a b}}\n" + read("a"), H), "a", "helper call in a branch not taken at run time")
add("f27_in_if_true", P("    set c 1\n    if {$c} {h {a b}}\n" + read("a"), H), "a", "helper call in a branch taken at run time (path-dependent statically)", amb=True)
add("f28_unlisted_c", P("    h {a b}\n" + read("c"), H), "c", "read of non-listed name after h {a b}")
add("f29_break_before_write", P("    h {a b}\n" + read("a"), "proc h {l} {foreach n $l {break; upvar 1 $n v; set v 1}}\n"), "a", "foreach with break before the write")
REC = "proc h {l} {foreach n $l {upvar 1 $n v; set v 1}; if {[incr ::depth] < 2} {h $l}}\n"
add("f30_recursive_listed", P("    h {a b}\n" + read("a"), REC), "a", "recursive helper; read a")
add("f31_recursive_unlisted", P("    h {a b}\n" + read("c"), REC), "c", "recursive helper; read c")
LATE_P = "proc p {} {\n    h {a b}\n" + read("a") + "\n}\n"
add("f32_defined_after_listed", LATE_P + H + "p\n", "a", "helper defined after the proc that calls it; read a")
add("f33_defined_after_unlisted", (LATE_P.replace("puts $a", "puts $c")) + H + "p\n", "c", "helper defined after; read c")
add("f34_upvar0_local_alias", P("    h {a}\n" + read("a"), "proc h {l} {foreach n $l {upvar 0 $n v; set v 1}}\n"), "a", "upvar 0 aliases the helper's own frame, not the caller's")
add("f35_two_levels_up", P("    q\n" + read("a"), H + "proc q {} {h {a}}\n"), "a", "q calls h {a}: writes q's frame, not p's")
add("f36_two_levels_inner_read", H + "proc q {} {\n    h {a}\n" + read("a") + "\n}\nq\n", "a", "q reads its own a after h {a}")
add("f37_empty_list", P("    h {}\n" + read("a"), H), "a", "empty list writes nothing")
add("f38_bare_word", P("    h a\n" + read("a"), H), "a", "bare-word one-name list")
add("f39_cmdsubst_list", P("    h [list a b]\n" + read("a"), H), "a", "list from [list a b]; must stay silent")
add("f40_name_with_space", P("    h {{a b}}\n    puts ${a b} ;# TARGET", H), "a b", "name with a space ({a b} as one element)")
add("f41_lappend_in_helper", P("    h {a b}\n" + read("b"), "proc h {l} {foreach n $l {upvar 1 $n v; lappend v 1}}\n"), "b", "helper writes with lappend")
LM = "proc h {l} {lmap n $l {upvar 1 $n v; set v 1}}\n"
add("f42_lmap_arg_listed", P("    h {a}\n" + read("a"), LM), "a", "lmap over an argument list; read a")
add("f43_lmap_arg_unlisted", P("    h {a}\n" + read("b"), LM), "b", "lmap over an argument list; read b")
PR = "proc h {l} {foreach {n m} $l {upvar 1 $n v; set v $m}}\n"
add("f44_pairs_arg_listed", P("    h {a 1 b 2}\n" + read("b"), PR), "b", "foreach {n m} over an argument list; read b")
add("f45_pairs_arg_unlisted", P("    h {a 1}\n" + read("b"), PR), "b", "foreach {n m} over argument list lacking b; read b")
UA = "proc h {l} {foreach n $l {uplevel 1 [list set $n 1]}}\n"
add("f46_uplevel_arg_listed", P("    h {a}\n" + read("a"), UA), "a", "uplevel 1 [list set $n 1] over argument list; read a")
add("f47_uplevel_arg_unlisted", P("    h {a}\n" + read("b"), UA), "b", "uplevel 1 [list set $n 1] over argument list; read b")
FRO = "proc h {l} {for {set i 0} {$i < [llength $l]} {incr i} {upvar 1 [lindex $l $i] v; set v 1}}\n"
add("f48_for_lindex_arg_listed", P("    h {a b}\n" + read("b"), FRO), "b", "for+lindex over an argument list; read b")
add("f49_for_lindex_arg_unlisted", P("    h {a b}\n" + read("c"), FRO), "c", "for+lindex over an argument list; read c")

import re as _re
HX = "proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}\n"
CALL = _re.compile(r"(?<!proc )\bh (\{\{[^}]*\}\}|\{[^}]*\}|\[list a b\]|\$names|a)(?=[ }\n])")
for _n, _f in list(FIX.items()):
    if H in _f["src"]:
        _s = CALL.sub(lambda m: "h " + m.group(1) + " 1", _f["src"].replace(H, HX))
        FIX["x" + _n[1:]] = dict(_f, src=_s, note=_f["note"] + " [value passed as formal: set v $x]")
add("g01_info_exists_unlisted", P("    h {a} 1\n    puts [info exists b] ;# TARGET", HX), "b", "info exists on a non-listed name (not a read; tclsh ok)")
add("g02_info_exists_listed", P("    h {a} 1\n    puts [info exists a] ;# TARGET", HX), "a", "info exists on a listed name (tclsh ok)")
add("g03_info_exists_then_read_unlisted", P("    h {a} 1\n    puts [info exists b]\n" + read("b"), HX), "b", "info exists b then read b")

add("g04_list_info_exists_no_helper", P("    puts [list [info exists zz]] ;# TARGET"), "zz", "no helper at all: info exists nested in [list] inside puts (tclsh ok)", scope="out")
DUPH = "proc init {names names value} {foreach name $names {upvar $name cell; set cell $value}}\n"
add("g05_dup_formal_info_exists_list", P("    init {first} {second} 1\n    puts [list [info exists first] [info exists second]] ;# TARGET\n    return $first", DUPH), "second", "chunk's bound-first control, minimal: tclsh prints 1 0, exit 0")
add("g06_dup_formal_read_second", P("    init {first} {second} 1\n    return $second ;# TARGET", DUPH), "second", "duplicate formal; real read of unwritten second (tclsh errors)")
add("g07_dup_formal_read_first", P("    init {first} {second} 1\n    return $first ;# TARGET", DUPH), "first", "duplicate formal; read of first (tclsh ok)")


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, timeout=300, **kw)

def sh(path): return hashlib.sha256(open(path, "rb").read()).hexdigest()

def tclsh(ver, path):
    r = run([f"{BIN}/tclsh{ver}", path])
    pl = run([f"{BIN}/tclsh{ver}"], input="puts [info patchlevel]") if False else None
    return dict(status=r.returncode, stdout=r.stdout.strip(), stderr=r.stderr.strip().splitlines()[:1])

def patchlevel(ver):
    r = subprocess.run([f"{BIN}/tclsh{ver}"], input="puts [info patchlevel]", capture_output=True, text=True)
    return r.stdout.strip()

def cli(ver, files, isolate=True):
    """One `tcl diag` per file. isolate=True copies the file alone into a fresh directory first: the CLI
    otherwise sees sibling files of the same directory and same-named helpers in them change the result
    (observed: x28 W210 silent when run next to the other 70 fixtures, W210 when alone)."""
    with ThreadPoolExecutor(6) as ex:
        parts = list(ex.map(lambda f: cli1(ver, f, isolate), files))
    out = parts[0]; out["diagnostics"] = [x for p in parts for x in p["diagnostics"]]
    return out

def cli1(ver, f, isolate):
    if isolate:
        wd = os.path.join(SCR, "cli", os.path.basename(f)[:-4] + "_" + ver)
        shutil.rmtree(wd, ignore_errors=True); os.makedirs(wd)
        src = f; f = os.path.join(wd, os.path.basename(f)); shutil.copy(src, f)
    else:
        src = f; wd = os.path.dirname(f)
    r = run(["python3", PROBE, "diag", "--json", "--tcl-bin", TCL, "--dialect", f"tcl{ver}", "--show-suppressed", f], cwd=wd)
    d = json.loads(r.stdout)
    for x in d["diagnostics"]:
        x["file"] = src
    return d

def lsp(ver, path, tag):
    wd = os.path.join(SCR, "lsp", tag + "_" + ver)
    shutil.rmtree(wd, ignore_errors=True); os.makedirs(wd)
    dst = os.path.join(wd, os.path.basename(path)); shutil.copy(path, dst)
    r = run(["python3", PROBE, "lsp", "diagnostics", dst, "--settle", "--language-id", f"tcl{ver}",
             "--server-bin", LSP, "--json"])
    d = json.loads(r.stdout)
    return d["result"]["diagnostics"], d["result"]["publish"]

def w210(diags, line1=None, key1="line1"):
    return [x for x in diags if x["code"] == "W210" and not x.get("suppressed")]

def classify(truth, warned):
    if truth == "error": return "TP" if warned else "FN"
    if truth == "ok": return "FP" if warned else "TN"
    return "n/a"

def main():
    os.makedirs(FX, exist_ok=True)
    for f in os.listdir(FX):
        if f.endswith(".tcl"): os.remove(os.path.join(FX, f))
    res = dict(binaries={}, patchlevels={v: patchlevel(v) for v in VERS})
    for b in (TCL, LSP):
        st = os.stat(b)
        res["binaries"][b] = dict(mtime_utc=__import__("datetime").datetime.fromtimestamp(st.st_mtime, __import__("datetime").timezone.utc).isoformat(), sha256=sh(b))
    res["rc_head"] = run(["git", "-C", "/home/user/rc", "rev-parse", "HEAD"]).stdout.strip()

    # ---- Part 1: rerun the chunk's comparisons
    part1 = {"cases": []}
    files = ORIG + DUP + LEG
    nat = {}
    for f in files:
        for v in VERS:
            nat[(f, v)] = tclsh(v, f)
    cl = {v: cli(v, files) for v in VERS}
    cl_in = {v: cli(v, files, isolate=False) for v in VERS}
    with ThreadPoolExecutor(6) as ex:
        futs = {(f, v): ex.submit(lsp, v, f, os.path.basename(f)[:-4] + "_p1") for f in ORIG + DUP for v in VERS}
        ls = {k: fu.result() for k, fu in futs.items()}
    for f in files:
        for v in VERS:
            c = [(x["line1"], x["col1"]) for x in cl[v]["diagnostics"] if x["file"] == f and x["code"] == "W210" and not x["suppressed"]]
            sup = [x for x in cl[v]["diagnostics"] if x["file"] == f and x["code"] == "W210" and x["suppressed"]]
            row = dict(file=f.replace(AUDIT + "/", ""), version=v, native_status=nat[(f, v)]["status"],
                       native_stderr=nat[(f, v)]["stderr"], cli_w210_line1_col1=c, w210_suppressed_rows=len(sup))
            row['cli_inplace_w210_line1_col1'] = [(x['line1'], x['col1']) for x in cl_in[v]['diagnostics'] if x['file'] == f and x['code'] == 'W210' and not x['suppressed']]
            if (f, v) in ls:
                l = [(x["line0"], x["col0"]) for x in w210(ls[(f, v)][0])]
                row["lsp_w210_line0_col0"] = l
                row["lsp_publish"] = ls[(f, v)][1]
                row["cli_lsp_agree"] = sorted((a - 1, b - 1) for a, b in c) == sorted(l)
            part1["cases"].append(row)
    res["part1"] = part1

    # ---- Part 2: own fixtures
    for n, fx in FIX.items():
        src = fx["src"]
        open(os.path.join(FX, n + ".tcl"), "w").write(src)
        fx["target_line1"] = [i + 1 for i, ln in enumerate(src.splitlines()) if "# TARGET" in ln][0]
    paths = {n: os.path.join(FX, n + ".tcl") for n in FIX}
    cl2 = {v: cli(v, list(paths.values())) for v in VERS}
    with ThreadPoolExecutor(6) as ex:
        futs = {(n, v): ex.submit(lsp, v, paths[n], n) for n in FIX for v in LSP_VERS}
        ls2 = {k: fu.result() for k, fu in futs.items()}
    rows = []
    for n, fx in FIX.items():
        for v in VERS:
            t = tclsh(v, paths[n])
            if t["status"] == 0: truth = "ok"
            elif t["stderr"] and "can't read" in t["stderr"][0]: truth = "error"
            else: truth = "other"
            diags = [x for x in cl2[v]["diagnostics"] if x["file"] == paths[n]]
            ws = [x for x in diags if x["code"] == "W210" and not x["suppressed"]]
            at_t = [x for x in ws if x["line1"] == fx["target_line1"]]
            row = dict(fixture=n, version=v, scope=fx["scope"], ambiguous=fx["ambiguous"], note=fx["note"],
                       target_var=fx["var"], target_line1=fx["target_line1"], tclsh_truth=truth,
                       tclsh_stdout=t["stdout"], tclsh_stderr=t["stderr"],
                       cli_w210=[(x["line1"], x["col1"], x["message"]) for x in ws], cli_w210_at_target=bool(at_t),
                       cli_w210_elsewhere=len(ws) - len(at_t),
                       cli_suppressed_w210=sum(1 for x in diags if x["code"] == "W210" and x["suppressed"]),
                       cli_class=classify(truth, bool(ws)))
            if (n, v) in ls2:
                lw = w210(ls2[(n, v)][0])
                row["lsp_w210_line0_col0"] = [(x["line0"], x["col0"], x["message"]) for x in lw]
                row["lsp_class"] = classify(truth, bool(lw))
                row["cli_lsp_disagree"] = bool(lw) != bool(ws)
            rows.append(row)
    res["part2"] = rows
    counts = {}
    for r in rows:
        for surf in ("cli_class", "lsp_class"):
            if surf in r:
                k = (surf[:3], r["version"], "ambiguous" if r["ambiguous"] else "determinate")
                counts.setdefault("/".join(k), {}).setdefault(r[surf], 0)
                counts["/".join(k)][r[surf]] += 1
    res["part2_counts"] = counts
    json.dump(res, open(os.path.join(HERE, "results.json"), "w"), indent=1, default=str)
    print("wrote results.json;", len(rows), "rows")

if __name__ == "__main__":
    main()
