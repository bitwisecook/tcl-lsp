import qlib,re
qlib.P.clear()
H='''proc cmp {a b} {return 0}
namespace eval a {
    proc g args {return ok$args}
    proc my-cmd args {return my}
    proc g.x args {return dot}
    proc g:x args {return colon}
    proc {g h} args {return space}
    proc g? args {return 1}
    proc = args {return eq}
    proc g(x) args {return paren}
    proc f {x} {%s}
}
a::f 1
'''
B=['{*}g 1','{*}{g 1}','{*}[list g 1]','puts [{*}g 1]','puts [{*}{g 1}]','"g" 1','{g} 1','puts ["g" 1]','puts [{g} 1]','puts [ g ]','puts [\n g 1\n]','puts [g\t1]','puts [g "a b"]','puts [g {a}]','puts [g [g]]','puts [g $x]$x','puts [g ${x}]','puts "a[g]b"','puts "a [g "b"] c"','puts {}[g]','puts a[g]','puts $x[g]','puts ${x}[g]','puts [list [g] [g]]','if {[g] eq "ok"} {puts 1} else {puts [g]}','if {$x} {g} else {g}','if {$x} "g"','if {$x} "puts [g]"','if {$x} {\n  # note "\n  puts [g]\n}','if {$x} {set y 1; puts [g]}','if {$x} {puts 1;g}','switch $x {1 {puts [g]}}','switch $x 1 {puts [g]}','switch -- $x {\n 1 -\n 2 {g}\n}','catch {g} ','catch g','foreach i {1} {g}','while {[g?] == 2} {}','puts [expr {[g?] ? "a" : "b"}]','puts [expr {![g?]}]','puts [expr {([g?])}]','puts [expr "[g?]"]','puts [expr [g?]+1]','puts [string map {a b} [g]]','puts [string map [list a [g]] a]','puts [my-cmd]','puts [my-cmd]x','puts [g.x]','puts [g:x]','puts [{g h}]','puts ["g h"]','{g h}','puts [g(x)]','puts [= 1]','puts [lindex [g] 0]','puts [dict get [list a [g]] a]','puts \\\n  [g]','puts [\\\n  g]','puts "\\"[g]\\""','puts "\\[[g]\\]"','puts \\{[g]\\}','puts [subst {[g]}]','puts [subst "\\[g\\]"]','try {puts [g]} finally {}','puts [apply {{} {return}}][g]','puts [g][my-cmd]','puts [g;my-cmd]','puts [set z [g]]','puts "[g] and [my-cmd]"','puts <[g]>','puts ([g])','puts [g],[g]','::a::g','puts [::a::g]','a::g','puts [a::g]','puts [lsort -command cmp {b a}]','puts [cmp 1 2]','time {g}','puts [list {[g]} [g]]','g;','g ;# x','puts [regsub a b [g]]','puts [g -opt "x y" {z}]','puts [join [g 1 2] "]"]','puts "}[g]"','puts "]"[g]','puts {]}[g]']
for i,b in enumerate(B): qlib.P[f'o{i:02}']=H%b
