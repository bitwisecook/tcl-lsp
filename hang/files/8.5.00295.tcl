# @@00295@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set n {[set b 5]}
::tcltest::test t-0 d -body {
  puts "R:[expr {(($b ? 1.5 : 07) && ($b / $a))}]"
  eval {proc f {x} {global n; set n 4; return [expr {(true < (1.5 + [set n]))}]}}
  error 07
} -returnCodes 1 -match rec -result {}
catch {set ::a [list $b 1]} r; puts "S:$r"
::tcltest::test t-1 d -setup {
  break
  set i 0; while {$i < 1} {foreach a {1 2} {lappend c "$a-$c"}; incr i}
  namespace eval q {error [expr {3}]}
  set n [info exists c]
  incr c 2
} -body {
  foreach c {1 2} {set ::b [lindex {p q r} 2]; if {([set n] || abs($n))} {set b [f $b]} else {set c [expr {((07 ne 07) + ({a} ne 07))}]; if {$a} {puts "Q:[info exists c]"; set n [expr $b + $c]} else {set c 2}}}
} -returnCodes {0 1 2 3 4} -match rec -result {}
catch {set n [lindex {p q r} 0]} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
