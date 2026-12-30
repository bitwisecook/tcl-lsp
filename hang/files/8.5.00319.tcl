# @@00319@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -setup {
  set n [list $n 1]
  puts "Q:[expr {((1.5 eq $n) % 07)}]"
  for {set i 0} {$i < 2} {incr i} {uplevel #0 {if {(2 ? (1 == {a}) : "x")} {if {!1.5} {incr a $c} else {append c [f $n]}; set a 08} else {set a [llength $n]; set n [expr {(0 ne 07)}]}}}
  switch $c {1 {set ::n [expr $a + $n]} default {puts "Q:[expr {((1.5 == 1) ne ($a || true))}]"; uplevel 0 {unset -nocomplain n}}}
} -body {
  puts "R:[expr {("x" ne (1 % 0))}]"
  return [expr $a + $n]
  for {set i 0} {$i < 2} {incr i} {switch $c {1 {set c $b} default {set c [catch {expr $b + $c}]; puts "P:[expr {((1 ne [set a]) * "x")}]"}}; proc f {x} {global c; set a 4; return [expr {(3 ** (1 ? 2 : 1))}]}}
} -cleanup {
  lappend a [expr $b]
  uplevel #0 {set n x}
} -returnCodes 1 -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
