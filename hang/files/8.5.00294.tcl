# @@00294@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set b {1 }
set a 08
::tcltest::test t-0 d {} {
  switch $c {1 {set n [f $n]; proc f {x} {global n; set c 4; return [expr {(int(2) ** ($x < 07))}]}} default {if {((07 eq [set c]) || (3 || [set n]))} {set c [list $a 1]} else {set a [string length $b]}; break}}
} {}
catch {foreach c {1 2} {append b [expr "$c * 2"]; set c 1}} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
