"""Programs where an `unset` runs before or after a script that is data: warnings per build, and whether tclsh fails."""
import subprocess, sys, itertools, re, concurrent.futures as cf
UNS = {"plain": "unset f", "catch": "catch {unset f}", "catchrc": "set rc [catch {unset f} e]", "ifcatch": "if {[catch {unset f}]} {incr z}",
       "try": "try {unset f} on error e {}", "catch2": "catch {set q 1; unset f}", "two": "catch {unset g f}", "if1": "if {$n} {catch {unset f}}",
       "bracket": "catch [list unset f]", "read": "catch {puts $f}"}
RUN = {"switch": "set r [switch a $body]", "catch": "catch $body", "if": "if 1 $body", "evalb": "set r [catch $body m]", "time": "time $body", "tail": "set r [if 1 $body]"}
SH = {"for": "for {{set i 0}} {{$i < $n}} {{incr i}} {{\n{u}\n{r}\n}}", "foreach": "foreach i {{1 2}} {{\n{u}\n{r}\n}}", "while": "while {{[incr n -1] >= 0}} {{\n{u}\n{r}\n}}",
      "after": "foreach i {{1 2}} {{\n{r}\n{u}\n}}", "line": "{u}\n{r}", "rline": "{r}\n{u}", "nested": "foreach i {{1 2}} {{\n{u}\nforeach j {{1 2}} {{\n{r}\n}}\n}}",
      "cond": "foreach i {{1 2}} {{\nif {{$i==2}} {{\n{r}\n}}\n{u}\n}}", "outer": "{u}\nforeach j {{1 2}} {{\n{r}\n}}", "un2": "foreach i {{1 2}} {{\n{u}\n{r}\nunset -nocomplain f\n}}"}
BODY = {"set": "set f 1", "none": "list"}
def prog(s, u, r, b): return "proc m {n body} {\nset z 0\n" + SH[s].format(u=UNS[u], r=RUN[r]) + "\nreturn done\n}\nputs [catch {m 2 {%s}} e]:$e\n" % BODY[b]
bins = sys.argv[1:]
def one(k):
    s, u, r = k; p = f"p_{s}_{u}_{r}.tcl"; open(p, "w").write(prog(s, u, r, "set"))
    out = []
    for b in bins:
        t = subprocess.run([b, "diag", "--dialect", "tcl8.6", p], capture_output=True, text=True).stdout
        out.append(" ".join(sorted({f"{m[1]}@{m[0]}" for m in re.findall(r":(\d+:\d+): \w+\s+(W21[03])", t)} | {f"{m[1]}@{m[0]}" for m in re.findall(r"(\d+:\d+): warning\s+(W21[03])", t)})) or "-")
    # truth: does the unset fail for `f` in a run where the script sets it?
    tr = "proc bad args {}\nrename unset _u\nproc unset args {foreach v $args {if {[string index $v 0] ne {-} && $v eq {f} && {-nocomplain} ni $args && ![uplevel 1 [list info exists $v]]} {incr ::nf}}; uplevel 1 [list _u {*}$args]}\nset nf 0\n" + prog(s, u, r, "set") + "puts NF=$nf\n"
    q = subprocess.run(["tclsh8.6"], input=tr, capture_output=True, text=True).stdout
    return k, out, "fails" if re.search(r"NF=[1-9]", q) or "can't read" in q else ""
with cf.ThreadPoolExecutor(4) as ex: rows = list(ex.map(one, itertools.product(SH, UNS, RUN)))
for k, o, t in rows: print("\t".join(["/".join(k), *o, t]))
