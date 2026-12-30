# @@00315@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set b 2
proc g0 {} {
::tcltest::test t-0 d -setup {
  lappend b [info exists a]
  puts "Q:$c"
  set c [f $b]
  puts "R:$n"
  puts "Q:[expr {(3 % (3 / "x"))}]"
} -body {
  puts "R:[expr {(({a} == {a}) ? 3 : $n)}]"
  set ::c [llength $c]
} -cleanup {
  append a $a
  if {(abs({a}) * int(true))} {set ::b [info exists n]} else {eval {lappend c [f $c]}}
} -returnCodes error -match rec -result {}
}
catch {g0}
catch {lappend b [f $b]} r; puts "S:$r"
::tcltest::test t-1 d -constraints yes -setup {
  set n {[set b 5]}
} -body {
  proc f {x} {global b; set a 4; return [expr {1.5}]}
  set c [expr {(($n ** $a) || ([set a] < 1.5))}]
  puts "P:[info exists c]"
  set a [info exists c]
  return [lindex {p q r} 0]
} -returnCodes 1 -match rec -result {}
catch {lappend a [f $a]} r; puts "S:$r"
::tcltest::test t-2 d nosuch {
  set b "$a-$b"
  set a [string toupper ab$c]
} {}
catch {set n [info exists n]} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
