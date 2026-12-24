"""Replay of chunk 06's issues: python3 replay.py BINDIR PROBE (tcl_probe.py)."""
import collections, concurrent.futures as cf, json, os, re, subprocess, sys, tempfile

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

def check_refused(issue, what, files, name, at, new):
    d = write(files)
    res = lsp("rename", f"{d}/{name}", *at, "--new-name", new)
    error = str(res.get("error"))
    return row(issue, "already a method" in error and not res.get("locations"), what, error)

def check_editor(issue, what, src, at_complete, labels, at_hover, text):
    d = write({"a.tcl": src})
    offered = {i["label"] for i in lsp("completion", f"{d}/a.tcl", *at_complete).get("items", [])}
    hover = str(lsp("hover", f"{d}/a.tcl", *at_hover).get("contents"))
    return row(issue, labels <= offered and text in hover, what, f"{sorted(offered)} {hover[:60]!r}")

def check_refs(issue, what, files, name, at, want):
    d = write(files)
    res = lsp("references", f"{d}/{name}", *at, others=[f"{d}/{o}" for o in files if o != name])
    got = sorted([e["file"], e["line0"]] for e in res.get("locations", []))
    return row(issue, got == sorted(map(list, want)), what, f"{got} want {want}")

def check_lens(issue, what, src):
    d = write({"a.tcl": src})
    lenses = lsp("code-lens", f"{d}/a.tcl").get("lenses", [])
    return row(issue, bool(lenses) and all(l["agree"] for l in lenses), what,
               str([(l["text"], l["count"], l["refs_excl_decl"]) for l in lenses]))

INH = """oo::class create Base {
    method greet {} { return b }
}
oo::class create Kid {
    superclass Base
}
set v [Kid new]
puts [$v greet]
puts [[Kid new] greet]
"""
GROUP = """foreach c {c1 c2 c3} {
    oo::class create $c {
        method m {} { return hit }
    }
}
set a [c1 new]
set b [c2 new]
puts [$a m]
puts [$b m]
puts [[c3 new] m]
"""
LOOPCLS = """oo::class create class1 {}
oo::class create class2 {}
foreach class {
    class1
    class2
} {
    oo::define $class {
        method myMethod {args} { return hit }
    }
}
puts [[class1 new] myMethod]
"""
SELF = """oo::class create C {
    self method make {} { return self }
}
oo::objdefine C method build {} { return obj }
puts [C make]
puts [C build]
"""
KID = """oo::class create Kid {
    self method make {} { return k }
}
puts [Kid make]
"""
OTHER = """namespace eval other {
    oo::class create Kid {
        self method make {} { return o }
    }
    puts [Kid make]
}
"""
HELPER = """proc ::oo::Helpers::callback {method args} {
    list [uplevel 1 {namespace which my}] $method {*}$args
}
"""
def prop(body, before="oo::class create M { method other {} {} }\n"):
    return (before + "oo::configurable create C {\n    property p\n" + body +
            "}\nset o [C new]\n$o configure -nope 1\n")
NOTE = "proc note {} { return 1 }\n"
SELFNEW = """oo::class create Actual { method greet {} { return a } }
oo::class create Kid {
    self method new {} { return [Actual new] }
    method greet {} { return k }
}
puts [[Kid new] greet]
set k [Kid new]
puts [$k greet]
"""
EV = "package require tcl::chan::events\nset e [::tcl::chan::events create ::E1]\n"
K = "oo::class create K {method alpha {} {return hit}}\n"
ISSUE3224 = K + """namespace eval shim {}
K create ::shim::obj
namespace eval app {namespace path ::shim; obj alpha}
::shim::obj destroy
namespace eval app {obj alpha}
"""

def prop_case(what, src):
    """W127 exactly where tclsh 9.0 rejects the property."""
    d = write({"a.tcl": src})
    err = tclsh("9.0", f"{d}/a.tcl")[1]
    got = diag(src, "tcl9.0", {"W127"})
    return row(2993, bool(got) == ('bad property' in err), what, f"tclsh {err!r}, {got}")

two = {"a.tcl": KID + "source b.tcl\n", "b.tcl": OTHER}
# In `other`, `Kid` is the class c.tcl declares, not the one of this file.
SHADOW = {
    "a.tcl": KID + "source c.tcl\nnamespace eval other {\n    puts [Kid make]\n}\n",
    "c.tcl": "namespace eval other {\n    oo::class create Kid {\n        self method make {} { return o }\n    }\n}\n",
}
JOBS = [
    lambda: check_refs(2994, "C200 a nearer class in another file takes the call", SHADOW, "a.tcl", (1, 17), [("a.tcl", 1), ("a.tcl", 3)]),
    lambda: check_rename(2994, "C200 rename beside that call", SHADOW, "a.tcl", (1, 17), "zz"),
    lambda: check_rename(2994, "C11 rename from `[Kid new] greet`", {"a.tcl": INH}, "a.tcl", (8, 17), "hi"),
    lambda: check_rename(2994, "C197 rename from an inherited call", {"a.tcl": INH}, "a.tcl", (7, 10), "hi"),
    lambda: check_lens(2994, "C32 lens and references agree", GROUP),
    lambda: check_rename(2994, "C32 rename a grouped method", {"a.tcl": GROUP}, "a.tcl", (2, 15), "zz"),
    lambda: check_rename(2994, "C40 rename a class a loop names", {"a.tcl": LOOPCLS}, "a.tcl", (0, 18), "zz"),
    lambda: check_refused(2994, "C137 rename onto a `self method`", {"a.tcl": SELF}, "a.tcl", (3, 23), "make"),
    lambda: check_refused(2994, "C137 rename onto an objdefine method", {"a.tcl": SELF}, "a.tcl", (1, 16), "build"),
    lambda: check_rename(2994, "C200 rename `self method`, same class name elsewhere", two, "a.tcl", (1, 17), "zz"),
    lambda: check_refs(2994, "C200 its references", two, "a.tcl", (1, 17), [("a.tcl", 1), ("a.tcl", 3)]),
    lambda: check_diag(2956, "C219 helper at a global call", HELPER + "after 300 [callback Runtime x]\n", {"W123"}, ["W123@4"], ("tcl9.0",)),
    lambda: check_diag(2956, "C219 no helper declared", "after 300 [callback Runtime x]\n", {"W123"}, ["W123@1"], ("tcl9.0",)),
    lambda: check_diag(2956, "C219 control: helper in a method", HELPER + "oo::class create E {\n method R {} {}\n method s {w} {return [callback R $w]}\n}\nputs [[E new] s o]\n", {"W123"}, []),
    lambda: prop_case("C7 the class declares `configure` itself", prop("    method configure args { return custom }\n")),
    lambda: prop_case("C7 a plain property class", prop("")),
    lambda: prop_case("C201 `mixin -append`", prop("    mixin -append M\n")),
    lambda: prop_case("C201 `mixin -append` and an own `configure`", prop("    mixin -append M\n    method configure args { return custom }\n")),
    lambda: prop_case("C201 `mixin` replaces, own `configure`", prop("    mixin M\n    method configure args { return custom }\n")),
    lambda: check_refs(3007, "C77 a rebound `if` in a namespace", {"a.tcl": NOTE + "namespace eval a {\n    proc if {c b} {return ignored}\n    if {[note]} {puts nested}\n}\nnamespace eval b {\n    if {[note]} {puts nested}\n}\n"}, "a.tcl", (0, 6), [("a.tcl", 0), ("a.tcl", 6)]),
    lambda: check_refs(3007, "C77 a rebound `if` in a procedure body", {"a.tcl": NOTE + "namespace eval a {\n    proc run {} {\n        proc if {c b} {return ignored}\n        if {[note]} {puts nested}\n    }\n}\nnamespace eval b {\n    proc run {} { if {[note]} {puts nested} }\n}\n"}, "a.tcl", (0, 6), [("a.tcl", 0), ("a.tcl", 8)]),
    lambda: check_refs(3007, "C204 `new` answered by the class object: Kid", {"a.tcl": SELFNEW}, "a.tcl", (3, 12), [("a.tcl", 3)]),
    lambda: check_diag(3139, "the issue's program", EV + "$e nosuch\n$e watch ch\n", {"W308", "E002"}, ["W308@3", "E002@4"], ("tcl9.0",)),
    lambda: check_diag(3139, "control: good calls", EV + "$e watch ch {read write}\n$e allow read\n$e finalize c\n$e destroy\n", {"W308", "E002", "E003"}, [], ("tcl9.0",)),
    lambda: check_diag(3139, "a user subclass", "package require tcl::chan::events\noo::class create H {superclass ::tcl::chan::events}\nset h [H new]\n$h nosuch\n$h watch ch\n", {"W308", "E002"}, ["W308@4", "E002@5"], ("tcl9.0",)),
    lambda: check_editor(3139, "completion and hover on a subclass instance", "package require tcl::chan::events\noo::class create H {superclass ::tcl::chan::events; method own {} {}}\nset h [H new]\n$h watch ch {read}\n$h \n", (4, 3), {"own", "allow", "watch", "finalize"}, (3, 5), "watch thechannel eventmask"),
    lambda: check_diag(3224, "the issue's program", ISSUE3224, {"W123"}, ["W123@6"]),
    lambda: check_diag(3224, "control: an overridden `destroy`", ISSUE3224.replace("{return hit}}", "{return hit}; method destroy {} {}}"), {"W123"}, []),
    lambda: check_diag(3224, "control: another live instance", K + "K create a\nK create b\na destroy\nb alpha\na alpha\n", {"W123"}, ["W123@6"]),
    lambda: check_diag(3224, "a namespace path leads to a procedure", "oo::class create C {method m {} {return 1}}\nnamespace eval shim {proc obj {args} {return shim}}\nC create ::obj\nnamespace eval w {\n    namespace path ::shim\n    obj destroy\n}\n::obj nope\n", {"W308", "W123"}, ["W308@8"]),
]
with cf.ThreadPoolExecutor(3) as ex:
    rows = list(ex.map(lambda j: j(), JOBS))
for issue, ok, what, detail in rows:
    print(issue, "ok " if ok else "BAD", what, "|", detail)
bad = collections.Counter(r[0] for r in rows if not r[1])
print(dict(bad) or "all right", f"({sum(r[1] for r in rows)} of {len(rows)})")
