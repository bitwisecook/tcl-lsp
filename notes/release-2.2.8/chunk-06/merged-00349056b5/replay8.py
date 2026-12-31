"""More words with a method call for #3539: python3 replay8.py BINDIR PROBE. The programs of #3539, #3606 and #3630 are in replay6.py."""
import concurrent.futures as cf, pathlib, sys
sys.path.append(str(pathlib.Path(__file__).resolve().parent.parent / "merged-f3239f129f"))
from replay6 import at, one, refs, rename, A

CLASS = """oo::class create Widget {
    method draw {{n d}} {return $n}
    method two {} {return %s}
}
set w [Widget new]
puts [$w two]
puts %s
"""
FORMS = [
    ("[my draw]2", "[$w draw]2"),
    ("[my draw][my draw]", "[$w draw][$w draw]"),
    ("a[my draw]b", "a[$w draw]b"),
    ('"[my draw]2"', '"[$w draw]2"'),
    ("[my draw x][my draw y]2", "[$w draw x][$w draw y]2"),
    ("[my draw [my draw]2]3", "[$w draw [$w draw]2]3"),
    ("[my draw]-[my draw]", "[$w draw]-[$w draw]"),
    ("[list [my draw]2]", "[list [$w draw]2]"),
    ('[expr {"[my draw]2" eq "d2"}]', "[string length [$w draw]2]"),
    ("[set r [my draw]2]", "[set r [$w draw]2]"),
    ("[if {1} {set r [my draw]2}]", "[if {1} {set r [$w draw]2}]"),
]
JOBS = []
for inside, outside in FORMS:
    f = one(CLASS % (inside, outside))
    for what, needle, off in (("the definition", "method draw", 7), ("`my draw`", "my draw", 3), ("`$w draw`", "$w draw", 3)):
        JOBS.append(lambda f=f, what=what, needle=needle, off=off, inside=inside:
                    rename(3539, f"`{inside}`, from {what}", f, "a.tcl", at(f, "a.tcl", needle, 1, off)))
    JOBS.append(lambda f=f, inside=inside: refs(3539, f"`{inside}`, references", f, "a.tcl",
                                                at(f, "a.tcl", "method draw", 1, 7), A(2, 3, 7)))
two = {"lib.tcl": "oo::class create Widget {\n    method draw {} {return d}\n    method two {} {return [my draw]2}\n}\n",
       "main.tcl": "source lib.tcl\nset w [Widget new]\nputs [$w draw]2[$w two]\n"}
sub = one("oo::class create A {method draw {} {return d}}\noo::class create B {superclass A; method two {} {return [my draw]2}; method draw {} {return [next]3}}\n"
          "oo::class create C {superclass A; method two {} {return [my draw]2}}\nputs [[C new] two]\nputs [[C new] draw]2\n")
var = one("proc p {} {\n    set v 1\n    set w 2\n    puts [set v]$w[incr v]2\n    unset v\n    puts [info exists v]2\n}\np\n")
JOBS += [
    lambda: rename(3539, "class in a sourced file, from the definition", two, "lib.tcl", (1, 11), "main.tcl"),
    lambda: rename(3539, "class in a sourced file, from `$w draw`", two, "main.tcl", at(two, "main.tcl", "$w draw", 1, 3), "main.tcl"),
    lambda: rename(3539, "inherited method, from the definition", sub, "a.tcl", at(sub, "a.tcl", "method draw", 1, 7)),
    lambda: rename(3539, "inherited method, from `my draw` in the subclass", sub, "a.tcl", at(sub, "a.tcl", "my draw", 2, 3)),
    lambda: rename(3630, "a variable in `[set v]$w[incr v]2` and `unset v`", var, "a.tcl", (1, 8)),
]
if __name__ == "__main__":
    with cf.ThreadPoolExecutor(3) as ex:
        rows = list(ex.map(lambda j: j(), JOBS))
    for issue, ok, what, detail in rows:
        print(issue, "ok " if ok else "BAD", what, "|", detail)
    print(f"{sum(r[1] for r in rows)} of {len(rows)}")
