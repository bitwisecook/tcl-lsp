# @@00313@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -body {
  set ::n [expr $n + $c]
  puts "R:[info exists b]"
} -match rec -result {}
catch {uplevel 0 {set a 0}} r; puts "S:$r"
::tcltest::test t-1 d {
  set b 07
  eval {puts "Q:$a"}
  ::tcltest::test in-1 d -body {set a [join {a b} -]} -match rec -result {}
  lappend a [expr $b + $b]
  uplevel 0 {set i 0; while {$i < 0} {puts "Q:[expr {((0 / [set c]) / (2 ** 1.5))}]"; incr i}}
} {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
