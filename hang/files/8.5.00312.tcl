# @@00312@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set b {[set b 5]}
set n 0
set b x
::tcltest::test t-0 d -body {
  set i 0; while {$i < 2} {set c "$c-$b"; uplevel 0 {set c 0}; incr i}
  lappend n [f $b]
  break
  switch $a {1 {error [expr {true}]; puts "P:[info exists c]"} default {namespace eval q {puts "P:$c"; puts "R:[expr {[set n]}]"}; return [llength $a]}}
  set i 0; while {$i < 2} {set c [expr {({a} ne 07)}]; unset -nocomplain b; incr i}
} -match rec -result {}
catch {if {((2 - 07) && 0)} {puts "Q:[info exists n]"} else {set c [llength $c]; set b [join {a b} -]}} r; puts "S:$r"
if {[info exists a]} {
::tcltest::test t-1 d -body {
  puts "R:$c"
} -setup {
  if {double((07 - 3))} {uplevel 0 {set c $n}} else {foreach n {1 2} {set a [string length $a]}}
  continue
  lappend c [list $n 1]
  error [join {a b} -]
} -match rec -result {}
}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
