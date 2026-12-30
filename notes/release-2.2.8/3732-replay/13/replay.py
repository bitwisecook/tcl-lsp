"""replay.py TCL TCLVM [RELEASES]: chunk 13's issues of #3732 on tclsh 8.4 to 9.1.

Each program runs as written, after `tcl opt` (standard, full), after
`tcl minify --aggressive`, and in `tclvm`. All must do what tclsh does.
"""
import concurrent.futures as cf, itertools, os, pathlib, subprocess, sys, tempfile

TCL, TCLVM = sys.argv[1:3]
RELEASES = sys.argv[3].split(",") if len(sys.argv) > 3 else ["8.4", "8.5", "8.6", "9.0", "9.1"]
MAIN = """proc main {} {
    set x 5
    %s
    set x 6
    puts $x$::seen
}
main
"""
READ = "{[uplevel 1 {set ::seen $x}]}"


def grouped():
    """#3639: a top-level body that prints a parenthesised number."""
    bodies = ["puts [expr {%s}]", "set r [expr {%s}]; puts $r", "puts [string length [expr {%s}]]", "puts a[expr {%s}]b", "puts [expr {%s + 0}]"]
    values = ["(1.50)", "((1.50))", "(0x10)", "(1e2)", "( 007 )", "(2)"]
    wraps = ["if 1 {%s}", "if 0 {puts n} else {%s}", "if {1} {if 1 {%s}}", "if 0 {} elseif 1 {%s}", "foreach i 1 {%s}", "proc p {} {if 1 {%s}}\np"]
    for wrap, body, value in itertools.product(wraps, bodies, values):
        yield wrap % (body % value) + "\n"


def lambdas():
    """#3684: a lambda evaluates text that reads the caller's variable."""
    forms = ["expr $c", "if $c {}", "while $c break", "for {} $c {} break", "subst $c", "set q [expr $c]", "eval [list expr $c]", "catch {expr $c}"]
    for form in forms:
        text = READ if "while" not in form else "{[uplevel 1 {set ::seen $x}]*0}"
        yield MAIN % f"apply {{{{c}} {{{form}}}}} {text}"
        yield MAIN % f"set l {{{{c}} {{{form}}}}}\n    apply $l {text}"
        yield MAIN % f"set r [apply {{{{c}} {{{form}}}}} {text}]"
        yield MAIN % f"if 1 {{apply {{{{c}} {{{form}}}}} {text}}}"
        yield f"proc ev {{c}} {{{form}}}\n" + MAIN % f"ev {text}"
        yield MAIN % f"apply {{{{c}} {{{form}}}}} {{[uplevel 1 {{set x 7; set ::seen $x}}]}}"


def run(argv, script):
    with tempfile.TemporaryDirectory() as d:
        pathlib.Path(d, "t.tcl").write_text(script)
        r = subprocess.run([*argv, "t.tcl"], cwd=d, capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
        return r.returncode, r.stdout, r.stderr


def check(case):
    issue, script, release = case
    key = lambda r: (r[0], r[1], r[2].split("\n")[0])
    want = run([f"tclsh{release}"], script)
    rows = []
    for how, words in (("opt-standard", ["opt", "--profile", "standard"]), ("opt-full", ["opt", "--profile", "full"]), ("minify", ["minify", "--aggressive"])):
        text = run([TCL, *words, "--dialect", f"tcl{release}"], script)[1]
        rows.append((how, run([f"tclsh{release}"], text)))
    if TCLVM != "-":
        rows.append(("tclvm", run([TCLVM, "--tcl-version", release], script)))
    return [(issue, how, release, script, want, got) for how, got in rows if key(got) != key(want)], len(rows), want[0]


cases = [(3639, s, r) for s in grouped() for r in RELEASES]
cases += [(3684, s, r) for s in lambdas() for r in RELEASES if r != "8.4"]
total, bad = {}, []
with cf.ThreadPoolExecutor(int(os.environ.get("J", "4"))) as pool:
    for (issue, *_), (diffs, count, code) in zip(cases, pool.map(check, cases)):
        row = total.setdefault(issue, [0, 0, 0, 0])
        row[0] += 1; row[1] += count; row[2] += len(diffs); row[3] += code != 0
        bad += diffs
for issue, (programs, count, wrong, failing) in total.items():
    print(f"#{issue}: {programs} programs by release ({failing} fail in tclsh too), {count} runs, {wrong} differ")
for issue, how, release, script, want, got in bad[:40]:
    print(f"\n#{issue} {how} on {release}\n{script}  want {want}\n  got  {got}")
