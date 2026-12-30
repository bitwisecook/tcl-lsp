# @@00311@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -constraints yes -setup {
  set ::c [expr {[set n]}]
  ::tcltest::test in-1 d -body {switch $n {1 {set c [llength $n]; puts "P:[expr {!0}]"} default {puts "Q:[info exists a]"; set c [llength $a]}}; for {set i 0} {$i < 2} {incr i} {set c {1 }; set a [join {a b} -]}} -match rec -result {}
  puts "R:[info exists b]"
} -body {
  for {set i 0} {$i < 2} {incr i} {incr a $n; return [catch {expr $b + $c}]}
  puts "R:$a"
  eval {puts "R:$c"; if {((3 % "x") ** ([set n] < 3))} {puts "R:[expr {(($a % {a}) ne int(2))}]"} else {set a no; set a {$a}}}
  puts "R:[info exists a]"
} -match rec -result {}
catch {catch {append b 1.50} c} r; puts "S:$r"
::tcltest::test t-1 d -constraints nosuch -setup {
  lappend n [llength $a]
} -cleanup {
  set i 0; while {$i < 3} {uplevel #0 {puts "P:$c"; set n [join {a b} -]}; incr i}
  set c [catch {expr "$b * 2"}]
  namespace eval q {set a [string length $c]}
  trace add variable c write tr
} -body {
  incr a 2
} -match rec -result {}
catch {lappend n [llength $b]} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
