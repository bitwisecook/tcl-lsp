"""Paired, alternating child-CPU benchmark pinned to one CPU.

bench.py LABEL=CMD [LABEL=CMD ...] -- case[:n1,n2] ...   (env PAIRS, CPU)
CMD may hold {f}, replaced by the generated script.
"""
import os, sys, statistics as st, shlex, hashlib, json

CPU = int(os.environ.get("CPU", "3")); PAIRS = int(os.environ.get("PAIRS", "7"))
CASES = {
 "index0": ([1000,100000,1000000], 'proc t {{}} {{ set s [string repeat a {n}]; for {{set i 0}} {{$i<150}} {{incr i}} {{ set c [string index $s 0] }}; set c }}\nputs [t]'),
 "indexmid": ([1000,100000,1000000], 'proc t {{}} {{ set s [string repeat a {n}]; set m [expr {{[string length $s]/2}}]; for {{set i 0}} {{$i<150}} {{incr i}} {{ set c [string index $s $m] }}; set c }}\nputs [t]'),
 "indexend_u": ([1000,100000,1000000], 'proc t {{}} {{ set s [string repeat \\u00e9 {n}]; for {{set i 0}} {{$i<150}} {{incr i}} {{ set c [string index $s end] }}; string length $c }}\nputs [t]'),
 "indexscan": ([1000,5000,20000], 'proc t {{}} {{ set s [string repeat ab {n}]; set k 0; set l [string length $s]; for {{set i 0}} {{$i<$l}} {{incr i}} {{ if {{[string index $s $i] eq "b"}} {{incr k}} }}; set k }}\nputs [t]'),
 "rangehead": ([1000,100000,1000000], 'proc t {{}} {{ set s [string repeat a {n}]; for {{set i 0}} {{$i<150}} {{incr i}} {{ set c [string range $s 1 4] }}; set c }}\nputs [t]'),
 "firstmiss": ([10000,50000,200000], 'proc t {{}} {{ set h [string repeat a {n}]; set d "[string repeat a [expr {{{n}/2}}]]b"; for {{set i 0}} {{$i<10}} {{incr i}} {{ set c [string first $d $h] }}; set c }}\nputs [t]'),
 "lastmiss": ([10000,50000,200000], 'proc t {{}} {{ set h [string repeat a {n}]; set d "b[string repeat a [expr {{{n}/2}}]]"; for {{set i 0}} {{$i<10}} {{incr i}} {{ set c [string last $d $h] }}; set c }}\nputs [t]'),
 "firsthit": ([20000], 'proc t {{}} {{ set h [string repeat abc 1000]; for {{set i 0}} {{$i<{n}}} {{incr i}} {{ set c [string first b $h] }}; set c }}\nputs [t]'),
 "frames": ([2500,5000,10000,20000,40000], None),
 "reall": ([1000,4000,16000], 'proc t {{}} {{ set s [string repeat "ab1 " {n}]; regexp -all {{[0-9]}} $s }}\nputs [t]'),
 "resub": ([1000,4000,16000], 'proc t {{}} {{ set s [string repeat "ab1 " {n}]; string length [regsub -all {{[0-9]+}} $s <&>] }}\nputs [t]'),
 "resub_u": ([1000,4000,16000], 'proc t {{}} {{ set s [string repeat "\\u00e9b1 " {n}]; string length [regsub -all {{[0-9]+}} $s <&>] }}\nputs [t]'),
 "reloop": ([5000,20000], 'proc t {{}} {{ set k 0; for {{set i 0}} {{$i<{n}}} {{incr i}} {{ if {{[regexp {{^([a-z]+)-([0-9]+)(?:\\.([0-9]+))?$}} "abc-$i.5" -> a b c]}} {{ incr k $b }} }}; set k }}\nputs [t]'),
 "rebounded": ([200,800,3200], 'proc t {{}} {{ set s [string repeat "abcdefgh " {n}]; regexp -all {{[a-z]{{8,200}}}} $s }}\nputs [t]'),
 "pkgmany": ([100,400,1600,6400], 'for {{set i 0}} {{$i<{n}}} {{incr i}} {{ package ifneeded p 1.$i "package provide p 1.$i" }}\nfor {{set i 0}} {{$i<100}} {{incr i}} {{ package forget q; set v [package require p 1.0-1.50 1.60 1.70 1.80]; package provide z$i 1; package forget z$i; if {{$i<99}} {{ set s [package ifneeded p $v]; package forget p2 }} }}\nputs $v'),
 "pkgsel": ([100,400,1600,6400], 'for {{set i 0}} {{$i<{n}}} {{incr i}} {{ package ifneeded p 1.$i {{error stop}} }}\nset k 0; for {{set i 0}} {{$i<100}} {{incr i}} {{ incr k [catch {{package require p 1.2-1.4 1.6-1.9 1.10}}] }}\nputs $k'),
 "pkgreg": ([100,400,1600,6400], 'for {{set i 0}} {{$i<{n}}} {{incr i}} {{ package ifneeded p 1.$i {{error stop}} }}\nputs [llength [package versions p]]'),
 "pkgother": ([0,1000,10000], 'for {{set i 0}} {{$i<{n}}} {{incr i}} {{ package ifneeded u$i 1.0 {{error stop}} }}\npackage ifneeded p 1.0 {{error stop}}; set k 0; for {{set i 0}} {{$i<2000}} {{incr i}} {{ incr k [catch {{package require p 1.0}}]; incr k [llength [package versions p]] }}\nputs $k'),
 "nsdeep": ([50,100,200,400], 'set p {{}}; for {{set i 0}} {{$i<{n}}} {{incr i}} {{ append p ::n$i }}\nnamespace eval $p {{}}\nputs [namespace exists $p]'),
 "nswide": ([500,2000,8000], 'for {{set i 0}} {{$i<{n}}} {{incr i}} {{ namespace eval ::a::b::c::d::n$i {{}} }}\nputs [llength [namespace children ::a::b::c::d]]'),
 "empty": ([1], 'puts ok'),
}
def script(case, n):
    if case == "frames":
        return "".join(f'set v{i} "value {i}"\n' for i in range(n)) + f"puts $v{n-1}\n"
    return CASES[case][1].format(n=n) + "\n"

def run(cmd, f):
    r, w = os.pipe(); pid = os.fork()
    if pid == 0:
        os.sched_setaffinity(0, {CPU}); os.dup2(w, 1); os.dup2(w, 2); os.close(r)
        a = [x.replace("{f}", f) for x in shlex.split(cmd)]
        os.execvp(a[0], a)
    os.close(w); h = hashlib.sha256()
    out = b""
    while b := os.read(r, 65536): out += b
    os.close(r); _, status, ru = os.wait4(pid, 0)
    return ru.ru_utime + ru.ru_stime, (status, out)

def main():
    i = sys.argv.index("--"); labels = [a.split("=", 1) for a in sys.argv[1:i]]
    rows = []
    for spec in sys.argv[i+1:] or list(CASES):
        case, _, ns = spec.partition(":")
        for n in ([int(x) for x in ns.split(",")] if ns else CASES[case][0]):
            f = f"/tmp/bench/s/{case}-{n}.tcl"; open(f, "w").write(script(case, n))
            t = {l: [] for l, _ in labels}; o = {}
            for p in range(PAIRS):
                for l, c in (labels if p % 2 == 0 else labels[::-1]):
                    s, out = run(c, f); t[l].append(s); o.setdefault(l, set()).add(out)
            same = len(set().union(*o.values())) == 1
            cells = "  ".join(f"{l} {st.median(v)*1000:8.1f} [{min(v)*1000:.1f}-{max(v)*1000:.1f}]" for l, v in t.items())
            print(f"{case:11} n={n:<8} {cells}  same={same}" + ("" if same else " " + repr({l: [x[1][-80:] for x in s] for l, s in o.items()})), flush=True)
            rows.append({"case": case, "n": n, "ms": {l: [x*1000 for x in v] for l, v in t.items()}, "same": same})
    if os.environ.get("JSON"): json.dump(rows, open(os.environ["JSON"], "w"), indent=1)
main()
