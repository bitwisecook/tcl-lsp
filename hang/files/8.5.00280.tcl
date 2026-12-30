# @@00280@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set b x
::tcltest::test t-0 d -setup {
  foreach b {1 2} {switch $n {1 {lappend n [expr $n]} default {set c [string toupper ab$n]}}; set b [expr $n]}
  for {set i 0} {$i < 2} {incr i} {append a [lindex {p q r} 0]}
  ::tcltest::test in-1 d -body {append a [catch {expr {07}}]; set ::n [string length $c]} -match rec -result {}
  continue
} -body {
  set i 0; while {$i < 1} {::tcltest::test in-1 d -body {set a [expr $a+2]; append a [join {a b} -]} -match rec -result {}; catch {incr b 2; puts "Q:[expr {(1 < 2)}]"} m; incr i}
  puts "R:$a"
} -cleanup {
  uplevel 0 {set c [expr {[set a]}]}
  puts "R:[info exists n]"
} -returnCodes error -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
