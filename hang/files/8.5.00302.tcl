# @@00302@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set n 07
set n x
::tcltest::test t-0 d -setup {
  trace add variable b write tr
  for {set i 0} {$i < 2} {incr i} {set b [catch {expr $n}]; puts "Q:[expr {((1.5 || 07) - (1.5 eq "x"))}]"}
} -body {
  switch $b {1 {uplevel #0 {incr a ; set b [string length $n]}} default {set b [expr $c + $b]}}
  eval {puts "P:[info exists n]"; namespace eval q {puts "R:[info exists c]"; set a [lindex {p q r} 2]}}
  namespace eval q {set a [f $a]}
  uplevel #0 {append c [join {a b} -]; uplevel 0 {puts "Q:$n"; set b [string toupper ab$n]}}
  puts "R:[info exists n]"
} -returnCodes {0 1 2 3 4} -match rec -result {}
catch {continue} r; puts "S:$r"
if {[info exists a]} {
::tcltest::test t-1 d -setup {
  puts "Q:[expr {(07 == (1.5 ** $a))}]"
  switch $b {1 {set ::b [catch {expr $b + $n}]; foreach n {1 2} {set b [expr {{a}}]; incr c $n}} default {incr n 2}}
  continue
} -body {
  lappend a [join {a b} -]
  return [join {a b} -]
  set b [expr {(abs("x") && ({a} ? 0 : true))}]
  proc f {x} {global b; set a 4; return [expr {(abs(1) ? (07 ? "x" : $x) : (3 ne [set b]))}]}
  incr a 
} -cleanup {
  if {2} {unset a} else {switch $b {1 {puts "Q:$a"} default {set a [list $b 1]; set b $b}}}
} -match rec -result {}
}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
