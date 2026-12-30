# @@00301@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set a 07
set a 2
if {[info exists a]} {
::tcltest::test t-0 d -constraints yes -setup {
  if {1} {catch {lappend a [catch {expr {((2 && "x") eq 1.5)}}]; append n $c} ; puts "Q:[info exists n]"} else {puts "Q:[info exists n]"}
  lappend b [expr {double(1)}]
  append c [expr $n+3]
  trace add variable n write tr
  set i 0; while {$i < 2} {expr {($n || $c)}; set b [llength $a]; incr i}
} -body {
  switch $n {1 {puts "R:$c"; if {(true - $n)} {puts "R:[info exists n]"} else {set c [info exists c]}} default {set c [lindex {p q r} 1]}}
  append c [join {a b} -]
  uplevel #0 {set c {a b}; lappend b [llength $b]}
  foreach n {1 2} {if {$b} {set b [string toupper ab$a]} else {incr a 2; puts "P:$n"}; catch {set a [list $b 1]} m}
  unset b
} -cleanup {
  continue
} -match rec -result {}
}
catch {uplevel #0 {if {(!{a} + (0 + 07))} {puts "Q:$c"; set n no} else {unset -nocomplain b}}} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
