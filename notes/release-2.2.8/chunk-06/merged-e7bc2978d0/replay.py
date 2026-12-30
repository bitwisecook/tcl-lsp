"""Replay of chunk 06's issues: python3 replay.py BINDIR PROBE (tcl_probe.py)."""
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


def refused(issue, what, files, name, at, reason):
    d = write(files)
    res = lsp("rename", f"{d}/{name}", *at, "--new-name", "fresh", others=[f"{d}/{o}" for o in files if o != name])
    return row(issue, reason in str(res.get("error")) and not res.get("locations"), what, str(res.get("error"))[:200])

def complete(marked):
    line = marked.index("|")
    d = write({"a.tcl": marked.replace("|", "", 1)})
    got = {i["label"] for i in lsp("completion", f"{d}/a.tcl", 0, line).get("items", [])}
    return row(3540, "length" in got, marked, f"{len(got)} offered")

def opt(first, what):
    body = "proc ::n::p {x} {\n    set a false\n    set b false\n    set c 1\n    foreach q $x {puts $a$b$c}\n}\n"
    d = write({"a.tcl": first + body})
    r = subprocess.run([f"{BIN}/tcl", "opt", "--profile", "full", "--dialect", "tcl8.6", f"{d}/a.tcl"],
                       capture_output=True, text=True)
    return row(3412, "set a false\n" not in r.stdout and "foreach q" in r.stdout, what, repr(r.stdout[-130:]))

def refused_rename(dest):
    src = f"proc srcQ {{}} {{return ok}}\nrename srcQ {dest}\nsrcQ\n"
    d = write({"a.tcl": src})
    err = tclsh("8.6", f"{d}/a.tcl")[1]
    got = diag(src, "tcl8.6", {"W123", "W128"})
    return row(3204, "already exists" in err and not got, f"rename onto {dest}", f"tclsh {err!r}, {got}")

FACTORY = """namespace eval ::T {}
%sproc ::T::NSNormalize {namespace qualname} {
    if {![string match ::* $qualname]} {
        set qualname ${namespace}::$qualname
    }
    regsub -all {::+} $qualname "::"
}
oo::class create ::T::Mother { superclass oo::class }
proc ::T::mkdialect {name} {
    set NSPACE [NSNormalize [uplevel 1 {namespace current}] $name]
    ::T::Mother create ${NSPACE}::class { superclass ::T::Mother }
}
proc ::T::prefix {} {%s}
%s::T::prefix
::T::mkdialect ::T::D
::T::D::class create ::T::W {method go {} {return went}}
puts [[::T::W new] go]
"""
HELP = "proc ::T::helper {} {return done}\n"
def factory(what, before, body, between=""):
    """The class is a symbol exactly where tclsh reaches its creation."""
    src = FACTORY % (before, body, between)
    d = write({"a.tcl": src})
    out, err = tclsh("9.0", f"{d}/a.tcl")
    names = json.dumps(lsp("symbols", f"{d}/a.tcl"))
    listed = "::T::W" in names or '"W"' in names
    return row(3202, listed == (out == "went\n"), what, f"tclsh {out!r} {err!r}, symbol {listed}")

def tokens(src):
    sys.path.insert(0, os.path.dirname(PROBE))
    import tcl_probe
    d = pathlib.Path(write({"a.tcl": src}))
    with tcl_probe.LspSession(d, pathlib.Path(f"{BIN}/tcl-lsp-server")) as s:
        uri = s.open(d / "a.tcl", "tcl9.0")
        data = s.request("textDocument/semanticTokens/full", {"textDocument": {"uri": uri}})["data"]
    line = col = 0
    out = []
    for i in range(0, len(data), 5):
        dl, dc, n, kind, mod = data[i:i + 5]
        line, col = line + dl, dc if dl else col + dc
        out.append((line, col, n, kind, mod))
    return out

EDITTAB = """oo::class create L {method edittab page {return base}}
L create lay
oo::objdefine lay %smethod edittab {page} {
    # Only scratch documents have editable titles.
    variable Editor
    if {[{*}$Editor Scratch $page]} {
        return [next $page]
    }
}
"""
def highlight(prefix):
    short, long = ([t for t in tokens(EDITTAB % p) if t[0] > 2] for p in ("", prefix))
    return row(3582, short == long and len(long) > 8, f"body after `{prefix}method`", f"{len(long)} tokens, short form {len(short)}")

CONF = """ltm rule /Common/a {
when HTTP_REQUEST {
    # a %s here
    pool /Common/p1
}
}
ltm pool /Common/p1 { }
ltm virtual /Common/v {
    destination /Common/192.0.2.1:80
    pool /Common/p1
    rules { /Common/a }
}
ltm pool /Common/p2 { monitor /Common/missing }
"""
def f5(*args):
    got = []
    for mark in ('"', "x"):
        d = write({"a.conf": CONF % mark})
        r = subprocess.run([f"{BIN}/f5-query", *args, "a.conf"], cwd=d, capture_output=True, text=True)
        got.append((r.stdout + r.stderr).replace(d, ""))
    return row(3591, got[0] == got[1] and len(got[0]) > 5, "f5-query " + " ".join(args), repr(got[0][:300]))

TWICE = """namespace eval src {proc p {} {return src}; namespace export p}
proc other {} {return other}
proc third {} {return third}
namespace eval dst {namespace import ::src::p}
interp alias {} ::dst::p {} ::other
puts [dst::p]
interp alias {} ::dst::p {} ::third
"""
FORCED = """namespace eval src {proc p {} {return src}; namespace export p}
namespace eval other {proc p {} {return other}; namespace export p}
namespace eval dst {namespace import ::src::p}
namespace eval src {namespace import -force ::other::p}
puts [dst::p]
"""
TOP = """namespace eval a {proc p {} {return 1}; namespace export p}
namespace eval b {namespace import ::a::p}
interp alias {} ::top {} ::b::p
puts [top]
puts [b::p]
"""
CLASS = """namespace eval src {oo::class create C {method m {} {}}; namespace export C}
namespace eval dst {namespace import ::src::C}
puts [dst::C new]
"""
def lines(what, src, at, has=(), lacks=()):
    d = write({"a.tcl": src})
    got = {e["line0"] for e in lsp("references", f"{d}/a.tcl", *at).get("locations", [])}
    return row(3196, set(has) <= got and not set(lacks) & got, what, f"{sorted(got)}")

LIB = "namespace eval e {proc helper {} {return 1}; proc w {} {return [helper][e helper]}}\nproc out {} {return [e helper][::e::helper]}\n"
MAIN = "source lib.tcl\nnamespace eval e {namespace export helper; namespace ensemble create}\nputs [e helper][e::w][out]\n"
NEST = """namespace eval a {
    namespace eval b {proc helper {} {return h}; namespace export helper; namespace ensemble create}
    namespace export b
    namespace ensemble create
}
puts [a b helper]
"""
MAP = """namespace eval m {proc helper {} {return h}}
namespace ensemble create -command m::go -map [list helper ::m::helper]
puts [m::go helper][m::helper]
"""
LOOP = "foreach n {a b} {namespace eval $n {proc work {} {return hit}; proc go {} {work}}}\nputs [a::work][b::work][a::go]\n"

JOBS = [lambda m=m: complete(m) for m in [
    "set a 1; string le|", "if {1} {string le| abc}", "proc p {} {string le| abc}",
    "time {set c [string le| abc]} 3", "after 10 {set c [string le| abc]}",
    "try {set c [string le| abc]} finally {}", "try {} finally {set c [string le| abc]}",
    "oo::define C {method m {} {set c [string le| abc]}}", "if {[catch {set c [string le| abc]} m]} {}",
    "if {1} {set c [expr {[string le|}"]]
JOBS += [
    lambda: opt("", "control: no ensemble"),
    lambda: opt("namespace eval ::n {namespace ensemble create}\n", "the issue's program"),
    lambda: opt("namespace eval ::n {namespace ensemble create -command ::n::go}\n", "`-command`"),
    lambda: opt("namespace eval ::n {namespace ensemble create -map {p ::n::p}}\n", "a literal `-map`"),
]
JOBS += [lambda t=t: refused_rename(t) for t in ("tclLog", "::tcl::mathop::+", "::oo::define", "set", "::tcl::dict::get", "auto_load")]
JOBS += [
    lambda: lines("a call between two aliases", TWICE, (0, 25), lacks=[5]),
    lambda: lines("a forced import over the source, old source", FORCED, (0, 25), lacks=[4]),
    lambda: lines("a forced import over the source, new source", FORCED, (1, 27), has=[4]),
    lambda: lines("L2 the alias of an import", TOP, (4, 9), has=[0, 1, 2, 3, 4]),
    lambda: lines("L3 an imported class", CLASS, (2, 12), has=[0, 1, 2]),
    lambda: factory("apply in ::T", HELP, "apply {{} {set q [helper]} ::T}"),
    lambda: factory("apply in T", HELP, "apply {{} {set q [helper]} T}"),
    lambda: factory("apply in ::Empty", "namespace eval ::Empty {}\n", "apply {{} {set q 1} ::Empty}"),
    lambda: factory("inscope ::T", HELP, "namespace inscope ::T {set q [helper]}"),
    lambda: factory("inscope ::Empty", "namespace eval ::Empty {}\n", "namespace inscope ::Empty {set q 1}"),
    lambda: factory("control: ::Missing made only in a procedure never called", "proc never {} {namespace eval ::Missing {}}\n", "apply {{} {set q 1} ::Missing}"),
    lambda: factory("control: ::Nope", "", "namespace inscope ::Nope {set q 1}"),
    lambda: factory("`{*}{}` gives apply no argument", "", "apply {{required} {return done}} {*}{}"),
    lambda: factory("F3 a callee that no call defines", "", "foreach x 1 {helper}", "proc ::T::pre {} {proc ::T::helper {} {}}\n"),
    lambda: factory("F4 an unset variable", "", "set ninja {set x}; eval $ninja"),
    lambda: factory("F4 a direct read of an unset variable", "", "set x"),
    lambda: highlight("::oo::objdefine::"),
    lambda: highlight("oo::objdefine::"),
    lambda: f5("query", ".ltm.pool[].name"),
    lambda: f5("validate"),
    lambda: f5("stats"),
    lambda: check_rename(3539, "ensemble made in the sourcing file, from the procedure", {"lib.tcl": LIB, "main.tcl": MAIN}, "lib.tcl", (0, 24), "fresh", main="main.tcl"),
    lambda: check_rename(3539, "the same, from a call", {"lib.tcl": LIB, "main.tcl": MAIN}, "lib.tcl", (1, 26), "fresh", main="main.tcl"),
    lambda: check_rename(3539, "nested ensembles", {"a.tcl": NEST}, "a.tcl", (1, 29), "fresh"),
    lambda: check_rename(3539, "`-map [list ...]`", {"a.tcl": MAP}, "a.tcl", (0, 24), "fresh"),
    lambda: refused(3539, "a body a loop runs in several namespaces", {"a.tcl": LOOP}, "a.tcl", (0, 42), "each of them"),
]
if __name__ == "__main__":
    with cf.ThreadPoolExecutor(3) as ex:
        rows = list(ex.map(lambda j: j(), JOBS))
    for issue, ok, what, detail in rows:
        print(issue, "ok " if ok else "BAD", what, "|", detail)
    bad = collections.Counter(r[0] for r in rows if not r[1])
    print(dict(bad) or "all right", f"({sum(r[1] for r in rows)} of {len(rows)})")
