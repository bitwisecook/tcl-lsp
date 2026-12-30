# @@00288@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set n {[set b 5]}
set a {a b}
::tcltest::test t-0 d -body {
  set c [llength $a]
  proc f {x} {global c; set a 4; return [expr {3}]}
} -cleanup {
  error [expr $a + $n]
  set b [f $b]
  error [f $b]
  if {(([set a] * {a}) + 2)} {continue; uplevel 0 {unset -nocomplain c}} else {uplevel #0 {lappend c x; set a [expr $a+1]}}
} -returnCodes {ok error return} -match rec -result {}
catch {trace add variable c write tr} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
