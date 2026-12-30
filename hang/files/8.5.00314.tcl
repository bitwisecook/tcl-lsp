# @@00314@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set c 2
if {[info exists a]} {
::tcltest::test t-0 d -constraints nosuch -setup {
  uplevel #0 {catch {set b [lindex {p q r} 1]; puts "R:[expr {$n}]"} b; proc f {x} {global b; set n 4; return [expr {(1 - (07 - "x"))}]}}
  return [llength $c]
  foreach c {1 2} {if {((3 * true) * {a})} {set c [catch {expr {((07 * [set a]) / 0)}}]} else {set b [list $c 1]}; trace add variable b write tr}
  set c [list $a 1]
  lappend n "$c-$a"
} -body {
  catch {incr a } m
  unset -nocomplain a
  foreach b {1 2} {continue}
  namespace eval q {trace add variable b write tr}
} -cleanup {
  uplevel 0 {set c [expr "$n * 2"]; incr a }
} -match rec -result {}
}
catch {incr a } r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
