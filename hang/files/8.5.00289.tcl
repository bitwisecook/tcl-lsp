# @@00289@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set n 2
set n 1
set a 2
::tcltest::test t-0 d -setup {
  uplevel #0 {lappend b "$a-$a"; set n [join {a b} -]}
  set a [join {a b} -]
  catch {puts "R:$n"} 
  foreach c {1 2} {unset a; if {((07 < 2) eq ("x" && [set a]))} {puts "R:[expr {int(($n % 1.5))}]"} else {set b [catch {expr $n + $a}]}}
  switch $a {1 {eval {puts "Q:[expr {((07 < [set c]) * true)}]"; unset n}} default {append b [llength $n]; set c [list $n 1]}}
} -body {
  append n [f $a]
  append c [join {a b} -]
} -cleanup {
  unset -nocomplain c
} -returnCodes {ok error return} -match rec -result {}
::tcltest::test t-1 d -setup {
  uplevel 0 {set b [lindex {p q r} 1]}
  set c [list $n 1]
  error [f $n]
  error [join {a b} -]
  incr b $n
} -body {
  catch {return {a b}; catch {if {(3 || (1 ** 1.5))} {puts "R:$n"} else {puts "Q:$n"}; set n [string length $c]} m} 
  for {set i 0} {$i < 2} {incr i} {set i 0; while {$i < 0} {set n "$n-$c"; incr i}}
} -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
