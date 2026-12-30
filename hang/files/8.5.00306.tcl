# @@00306@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set n 2
set a -3
foreach j {1 2} {
::tcltest::test t-0 d -constraints {} -setup {
  return [join {a b} -]
} -body {
  return $b
} -match rec -result {}
}
catch {puts "P:[expr {(3 == (07 eq {a}))}]"} r; puts "S:$r"
::tcltest::test t-1 d -body {
  ::tcltest::test in-1 d -body {set c {1 }} -match rec -result {}
  for {set i 0} {$i < 2} {incr i} {uplevel 0 {puts "R:[expr {!"x"}]"}; incr a 2}
  puts "Q:[expr {((3 + true) ne double(0))}]"
} -cleanup {
  uplevel #0 {return [expr $c + $a]}
  set a [expr $n]
  set b $a
  proc f {x} {global b; set c 4; return [expr {{a}}]}
  unset c
} -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
