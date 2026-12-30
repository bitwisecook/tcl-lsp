# @@00309@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set a -3
set b 2
::tcltest::test t-0 d -body {
  set n [lindex {p q r} 1]
  set c [lindex {p q r} 2]
  for {set i 0} {$i < 2} {incr i} {uplevel 0 {puts "R:[info exists b]"; set a [join {a b} -]}}
  expr {(!$n == (true * 2))}
} -setup {
  set i 0; while {$i < 2} {set a 08; incr i}
} -match rec -result {}
catch {return [expr {[set b]}]} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
