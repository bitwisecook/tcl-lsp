# @@00292@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set n 1
set b {a b}
set a 0
::tcltest::test t-0 d -setup {
  set i 0; while {$i < 2} {puts "P:$n"; incr i}
  puts "R:[info exists b]"
} -body {
  puts "Q:[expr {!07}]"
  foreach n {1 2} {lappend c [expr {((07 / 1) / $c)}]}
  puts "R:[info exists a]"
  puts "P:[expr {{a}}]"
} -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
