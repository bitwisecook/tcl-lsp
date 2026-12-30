# @@00285@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set c 0x1F
::tcltest::test t-0 d {
  set c [expr {!$b}]
  set n "$c-$n"
  eval {lappend c [expr {(!0 && (07 + 2))}]; uplevel #0 {puts "Q:$c"}}
  set c [catch {expr {((1 < [set b]) && 2)}}]
  eval {continue}
} {}
if {[info exists a]} {
::tcltest::test t-1 d -body {
  uplevel #0 {append c [llength $a]}
  puts "R:[expr {2}]"
} -cleanup {
  namespace eval q {incr c $b}
  return [expr "$c * 2"]
  expr {!2}
  error [f $b]
} -match rec -result {}
}
catch {continue} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
