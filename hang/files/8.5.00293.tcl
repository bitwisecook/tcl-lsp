# @@00293@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set b 1.50
::tcltest::test t-0 d -setup {
  namespace eval q {trace add variable b write tr; uplevel 0 {puts "P:[info exists a]"}}
  puts "Q:[expr {(([set b] ne {a}) % !1.5)}]"
} -body {
  if {07} {puts "R:[expr {$b}]"} else {expr {$c}}
  set b [string length $a]
} -returnCodes 1 -match rec -result {}
catch {incr n 2} r; puts "S:$r"
::tcltest::test t-1 d -setup {
  return [string length $a]
  expr $b+1
  proc f {x} {global c; set c 4; return [expr {(($x eq 07) ? $x : abs($x))}]}
} -body {
  catch {set b [llength $c]} 
  return 2
  proc f {x} {global b; set c 4; return [expr {int([set n])}]}
  incr a $n
  switch $c {1 {puts "P:$n"; set a [lindex {p q r} 2]} default {puts "R:$n"}}
} -returnCodes 1 -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
