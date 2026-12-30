# @@00308@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

if {[info exists a]} {
::tcltest::test t-0 d -setup {
  expr {(($n ? 0 : 1.5) == !"x")}
} -body {
  if {(1 ** (1 * $n))} {puts "P:[info exists a]"} else {if {true} {set a [expr $a+1]; lappend b [info exists n]} else {append n [catch {expr {(0 + ($n ** 0))}}]}}
  if {((07 / [set a]) ? 07 : 0)} {puts "P:[expr {(07 && 2)}]"; namespace eval q {set b [string length $b]; puts "Q:[expr {(1 / ({a} ? 0 : [set n]))}]"}} else {error [info exists n]}
  set a [f $n]
  puts "R:[info exists a]"
  eval {expr $b+1}
} -cleanup {
  break
  trace add variable b write tr
  puts "Q:[info exists n]"
  catch {puts "P:[expr {(true - 1.5)}]"} m
} -match rec -result {}
}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
