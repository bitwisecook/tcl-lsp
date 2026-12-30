# @@00303@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set a 07
set c {1 }
set a "1 + 2"
namespace eval z {
::tcltest::test t-0 d -setup {
  return [expr $a+1]
  error [lindex {p q r} 1]
  namespace eval q {catch {puts "Q:[expr {((0 ne [set n]) == (true == 07))}]"} m; uplevel 0 {puts "P:$n"; set n {}}}
  uplevel #0 {set a "$b-$b"; append n [expr $n + $a]}
} -body {
  return [string toupper ab$b]
  for {set i 0} {$i < 2} {incr i} {foreach n {1 2} {set a $n}}
  append a [catch {expr {$a}}]
} -cleanup {
  puts "R:[expr {07}]"
} -match rec -result {}
}
catch {puts "Q:[info exists a]"} r; puts "S:$r"
if {[info exists a]} {
::tcltest::test t-1 d -constraints nosuch -setup {
  proc f {x} {global b; set n 4; return [expr {(!1.5 || ($x && 1))}]}
  puts "Q:[expr {3}]"
  continue
  foreach b {1 2} {eval {if {"x"} {incr a } else {unset a}; set n [string length $b]}}
} -body {
  if {(("x" / {a}) ** (true == $n))} {unset a} else {set b [expr $n + $c]; ::tcltest::test in-1 d -body {if {{a}} {lappend a [string length $b]} else {puts "R:$b"; incr b $c}} -match rec -result {}}
  puts "P:[info exists a]"
} -returnCodes {0 1 2 3 4} -match rec -result {}
}
foreach j {1 2} {
::tcltest::test t-2 d -setup {
  incr c 2
  catch {eval {set c [catch {expr {(([set c] || [set c]) ** (2 < 0))}}]}} 
  foreach a {1 2} {set c [lindex {p q r} 2]}
} -body {
  set i 0; while {$i < 2} {incr n $c; set a [list $n 1]; incr i}
  foreach a {1 2} {incr b $b; puts "P:$a"}
  for {set i 0} {$i < 2} {incr i} {continue; eval {set n {$a}}}
  ::tcltest::test in-1 d -body {set n [string toupper ab$c]; error true} -match rec -result {}
} -match rec -result {}
}
catch {incr c } r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
