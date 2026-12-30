"""Replay of chunk 06's issues in PR #3727: python3 replay.py BINDIR PROBE (tcl_probe.py)."""
import collections, pathlib, concurrent.futures as cf, json, os, re, subprocess, sys, tempfile

BIN, PROBE = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
rows = []

def tclsh(ver, path):
    r = subprocess.run([f"tclsh{ver}", os.path.basename(path)], cwd=os.path.dirname(path),
                       capture_output=True, text=True, timeout=20)
    return r.stdout, (r.stderr.splitlines() or [""])[0]

def diag(src, dialect, codes):
    out = subprocess.run([f"{BIN}/tcl", "diag", "--json", "--dialect", dialect, "--source", src],
                         capture_output=True, text=True).stdout
    return sorted(f"{x['code']}@{x['line']}" for f in json.loads(out) for x in f["diagnostics"]
                  if x["code"] in codes)

def lsp(op, path, *args, others=()):
    also = [a for o in others for a in ("--also-open", o)]
    r = subprocess.run([sys.executable, PROBE, "lsp", op, path, *map(str, args), *also, "--json",
                        "--language-id", "tcl9.0", "--server-bin", f"{BIN}/tcl-lsp-server"],
                       capture_output=True, text=True)
    if not r.stdout.strip():
        return {"status": "ERROR " + r.stderr[-200:]}
    return json.loads(r.stdout)["result"]

def write(files):
    d = tempfile.mkdtemp()
    for name, text in files.items():
        with open(f"{d}/{name}", "w") as f:
            f.write(text)
    return d

def row(issue, ok, what, detail=""):
    return issue, ok, what, detail

def check_diag(issue, what, src, codes, want, dialects=("tcl8.6", "tcl9.0")):
    got = {d: diag(src, d, codes) for d in dialects}
    return row(issue, all(g == sorted(want) for g in got.values()), what, f"{got} want {want}")

def check_rename(issue, what, files, name, at, new, main="a.tcl", versions=("8.6", "9.0")):
    """The rename gives edits, and the program prints the same after them."""
    d = write(files)
    before = [tclsh(v, f"{d}/{main}") for v in versions]
    res = lsp("rename", f"{d}/{name}", *at, "--new-name", new,
              others=[f"{d}/{o}" for o in files if o != name])
    edits = collections.defaultdict(list)
    for e in res.get("locations", []):
        edits[e["file"]].append(e)
    for f, es in edits.items():
        lines = open(f"{d}/{f}").read().split("\n")
        for e in sorted(es, key=lambda e: (-e["line0"], -e["col0"])):
            l = lines[e["line0"]]
            lines[e["line0"]] = l[:e["col0"]] + e["new_text"] + l[e["end_col0"]:]
        open(f"{d}/{f}", "w").write("\n".join(lines))
    after = [tclsh(v, f"{d}/{main}") for v in versions]
    n = sum(map(len, edits.values()))
    return row(issue, n > 0 and before == after, what,
               f"{n} edits, before {before[-1]!r} after {after[-1]!r}")

def check_refs(issue, what, files, name, at, want):
    d = write(files)
    res = lsp("references", f"{d}/{name}", *at, others=[f"{d}/{o}" for o in files if o != name])
    got = sorted([e["file"], e["line0"]] for e in res.get("locations", []))
    return row(issue, got == sorted(map(list, want)), what, f"{got} want {want}")



def rename(issue, what, files, name, at, main="a.tcl", versions=("8.6", "9.0")):
    """Right when the program prints the same after the edits, or when the rename is refused with a reason."""
    d = write(files)
    before = [tclsh(v, f"{d}/{main}") for v in versions]
    res = lsp("rename", f"{d}/{name}", *at, "--new-name", "fresh", others=[f"{d}/{o}" for o in files if o != name])
    error = res.get("error")
    if error and not res.get("locations"):
        return row(issue, True, what, f"REFUSED {error}"[:260])
    edits = {(e["file"], e["line0"], e["col0"], e["end_col0"], e["new_text"]) for e in res.get("locations", [])}
    text = {f: open(f"{d}/{f}").read().split("\n") for f in files}
    for f, l, a, b, new in sorted(edits, key=lambda e: (e[0], e[1], -e[2])):
        text[f][l] = text[f][l][:a] + new + text[f][l][b:]
    for f, t in text.items():
        open(f"{d}/{f}", "w").write("\n".join(t))
    after = [tclsh(v, f"{d}/{main}") for v in versions]
    ran = all(not err for _, err in before)
    return row(issue, ran and bool(edits) and before == after, what,
               f"{len(edits)} edits at {sorted((f, l + 1) for f, l, *_ in edits)}, before {before[-1]!r} after {after[-1]!r}")

def at(files, name, needle, nth=1, off=0):
    """0-based position of the nth `needle` in a file."""
    text, i = files[name], -1
    for _ in range(nth):
        i = text.index(needle, i + 1)
    i += off
    return text.count("\n", 0, i), i - (text.rfind("\n", 0, i) + 1)

def refs(issue, what, files, name, pos, want, versions=()):
    """References as (file, 1-based line), without repeats."""
    d = write(files)
    res = lsp("references", f"{d}/{name}", *pos, others=[f"{d}/{o}" for o in files if o != name])
    got = sorted({(e["file"], e["line0"] + 1) for e in res.get("locations", [])})
    return row(issue, got == sorted(want), what, f"{got} want {sorted(want)}")

def one(src): return {"a.tcl": src}
def A(*lines): return [("a.tcl", n) for n in lines]

CMD = """proc cmd args {return [join $args -]}
proc p {o} {
    set r [$o a]
    append r $o
    append r [$o b]
    set x [$o d]
    append r $x [$o e $o]
    append r [{*}$o f]
    append r [list $o g]
    $o last
    return $r
}
puts [p cmd]
"""
UN = "proc p {} {\n    set v 1\n    puts $v\n%s\n    puts [info exists v]\n}\np\n"
def unset(form, what=None):
    f = one(UN % form)
    return [lambda: rename(3630, f"{what or form.strip()}, from `set`", f, "a.tcl", at(f, "a.tcl", "set v", 1, 4)),
            lambda: rename(3630, f"{what or form.strip()}, from the last `v`", f, "a.tcl", at(f, "a.tcl", "exists v", 1, 7))]

M = {"m.tcl": "proc p {} {return old}\nputs [p]\nrename p oldp\nproc p {} {return new}\nputs [p][oldp]\n",
     "c.tcl": "source m.tcl\nputs [p][oldp]\n"}
IMP = """namespace eval n {proc p {} {return OLD}; namespace export p}
namespace import ::n::%s
puts [p]
rename n::p n::old
namespace eval n {proc p {} {return NEW}}
puts [p]
puts [n::p]
"""
EXP = """namespace eval a {namespace export helper; proc helper {} {return a}}
namespace eval c {namespace import ::a::helper; proc u {} {helper}}
puts [c::u]
"""
GLOB = EXP.replace("import ::a::helper", "import ::a::*").replace("export helper", "export h*")
METHOD = """oo::class create Widget {method draw {} {return d}; method two {} {return [my draw]2}}
set w [Widget new]
puts [$w draw][$w two]
"""
PKG = "namespace eval pkg {variable version 1}\nnamespace eval pkg {puts $version}\n"
L4 = """namespace eval a {proc p {} {return 1}; namespace export p}
namespace eval b {namespace import ::a::p}
puts [b::p]
proc ::a::p {} {return 2}
puts [b::p]
"""
def lens(issue, what, src, want):
    d = write({"a.tcl": src})
    got = sorted({l["line0"] + 1 for l in lsp("code-lens", f"{d}/a.tcl").get("lenses", [])})
    return row(issue, got == want, what, f"{got} want {want}")
def defines(issue, what, src, pos, want):
    d = write({"a.tcl": src})
    got = sorted({l["line0"] + 1 for l in lsp("definition", f"{d}/a.tcl", *pos).get("locations", [])})
    return row(issue, want in got, what, f"{got} want {want}")

c, m = one(CMD), M
arr = one("set i 1\nset a(1) lindex\nputs [$a($i) {x y} 1]\nputs $i\n")
sub = one("proc p {} {\n    set x 1\n    puts [subst {$x}]\n}\np\n")
sim = one("set c lindex\nputs [$c {a b} 0]\n")
e, g, me, pk = one(EXP), one(GLOB), one(METHOD), one(PKG)
br, ev = one("proc {helper} {} {return q}\nputs [helper]\n"), one("proc helper {} {return q}\nputs [eval helper]\n")
imp, wild = one(IMP % "p"), one(IMP % "*")
JOBS = [
    lambda: rename(3606, "from the parameter", c, "a.tcl", (1, 8)),
    lambda: rename(3606, "from `[$o a]`", c, "a.tcl", at(c, "a.tcl", "$o a", 1, 1)),
    lambda: rename(3606, "from `{*}$o`", c, "a.tcl", at(c, "a.tcl", "{*}$o", 1, 4)),
    lambda: refs(3606, "references of the parameter", c, "a.tcl", (1, 8), A(2, 3, 4, 5, 6, 7, 8, 9, 10)),
    lambda: rename(3606, "`$c {a b} 0`, no TclOO", sim, "a.tcl", (0, 4)),
    lambda: rename(3606, "an array index `$a($i)`, from `set i`", arr, "a.tcl", (0, 4)),
    lambda: rename(3606, "the array of `$a($i)`", arr, "a.tcl", (1, 4)),
    lambda: rename(3606, "`subst {$x}`", sub, "a.tcl", (1, 8)),
]
for form in ("    unset v", "    unset -nocomplain v", "    unset -- v", "    if {1} {unset v}", "    set b 1\n    unset b v", "    catch {unset v}"):
    JOBS += unset(form)
top = one("set v 1\nputs $v\nunset v\nputs [info exists v]\n")
ary = one("proc p {} {\n    set a(x) 1\n    puts $a(x)\n    unset a(x)\n    puts [array size a]\n    unset a\n}\np\n")
tt = one("package require tcltest\n::tcltest::configure -verbose {}\n::tcltest::test t-1 {d} -body {\n    set v 1\n    set r $v\n    unset v\n    list $r [info exists v]\n} -result {1 0}\nputs $::tcltest::numTests(Passed)\n")
JOBS += [
    lambda: refs(3630, "references in the issue's program", one(UN % "    unset v"), "a.tcl", (1, 8), A(2, 3, 4, 5)),
    lambda: rename(3630, "at the top level", top, "a.tcl", (0, 4)),
    lambda: rename(3630, "`unset a(x)` and `unset a`", ary, "a.tcl", (1, 8)),
    lambda: rename(3630, "in the body of a tcltest test", tt, "a.tcl", at(tt, "a.tcl", "set v", 1, 4)),
    lambda: refs(3569, "references of the second `p`", m, "m.tcl", (3, 5), [("m.tcl", 4), ("m.tcl", 5), ("c.tcl", 2)]),
    lambda: refs(3569, "references of `p` in c.tcl", m, "c.tcl", (1, 6), [("m.tcl", 4), ("m.tcl", 5), ("c.tcl", 2)]),
    lambda: rename(3569, "rename the first `p`", m, "m.tcl", (0, 5), "c.tcl"),
    lambda: rename(3569, "rename the second `p`", m, "m.tcl", (3, 5), "c.tcl"),
    lambda: rename(3569, "rename `p` in c.tcl", m, "c.tcl", (1, 6), "c.tcl"),
    lambda: refs(3649, "the second `p`", imp, "a.tcl", (4, 23), A(5, 7)),
    lambda: refs(3649, "the first `p`", imp, "a.tcl", (0, 23), A(1, 2, 3, 4, 6)),
    lambda: refs(3649, "the second `p`, import ::n::*", wild, "a.tcl", (4, 23), A(5, 7)),
    lambda: refs(3649, "the first `p`, import ::n::*", wild, "a.tcl", (0, 23), A(1, 3, 4, 6)),
    lambda: rename(3649, "rename the second `p`", imp, "a.tcl", (4, 23)),
    lambda: rename(3649, "rename the first `p`", imp, "a.tcl", (0, 23)),
    lambda: refs(3196, "L4 references of the first `b::p` hold the first declaration", one(L4), "a.tcl", (2, 9), A(1, 2, 3, 4, 5)),
    lambda: defines(3196, "L4 definition of the first `b::p`", L4, (2, 9), 1),
    lambda: lens(3196, "L4 each declaration has a lens", L4, [1, 4]),
    lambda: rename(3539, "exported and imported, from the procedure", e, "a.tcl", at(e, "a.tcl", "proc helper", 1, 6)),
    lambda: rename(3539, "exported and imported, from the export", e, "a.tcl", at(e, "a.tcl", "export helper", 1, 8)),
    lambda: rename(3539, "exported and imported, from the import", e, "a.tcl", at(e, "a.tcl", "::a::helper", 1, 6)),
    lambda: rename(3539, "exported and imported, from the call", e, "a.tcl", at(e, "a.tcl", "{helper}", 1, 2)),
    lambda: rename(3539, "exported and imported with patterns", g, "a.tcl", at(g, "a.tcl", "proc helper", 1, 6)),
    lambda: rename(3539, "`proc {helper}`", br, "a.tcl", (0, 7)),
    lambda: rename(3539, "`eval helper`", ev, "a.tcl", (0, 7)),
    lambda: rename(3539, "method, from the definition", me, "a.tcl", at(me, "a.tcl", "method draw", 1, 8)),
    lambda: rename(3539, "method, from `my draw`", me, "a.tcl", at(me, "a.tcl", "my draw", 1, 4)),
    lambda: rename(3539, "method, from `$w draw`", me, "a.tcl", at(me, "a.tcl", "$w draw", 1, 4)),
    lambda: rename(3539, "variable in a reopened namespace", pk, "a.tcl", (0, 29)),
    lambda: rename(3539, "variable, from `$version`", pk, "a.tcl", at(pk, "a.tcl", "$version", 1, 2)),
]
if __name__ == "__main__":
    with cf.ThreadPoolExecutor(3) as ex:
        rows = list(ex.map(lambda j: j(), JOBS))
    for issue, ok, what, detail in rows:
        print(issue, "ok " if ok else "BAD", what, "|", detail)
    bad = collections.Counter(r[0] for r in rows if not r[1])
    print(dict(bad) or "all right", f"({sum(r[1] for r in rows)} of {len(rows)})")
