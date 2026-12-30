# @@00291@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set a 2
set c {a b}
if {[info exists a]} {
::tcltest::test t-0 d -constraints {} -setup {
  set c "$b-$c"
  puts "P:[expr {(($n || 0) || true)}]"
  lappend a 0x1F
  break
  catch {set n [lindex {p q r} 1]; ::tcltest::test in-1 d -body {set n [info exists n]; set n [expr {{a}}]} -match rec -result {}} a
} -body {
  if {!3} {puts "Q:[expr {((1.5 ne 0) && 2)}]"; trace add variable a write tr} else {set a [lindex {p q r} 2]; continue}
  for {set i 0} {$i < 2} {incr i} {set b [info exists n]}
} -cleanup {
  puts "R:$n"
  return [expr $a + $c]
  break
} -returnCodes {0 1 2 3 4} -match rec -result {}
}
catch {puts "Q:$n"} r; puts "S:$r"
::tcltest::test t-1 d -body {
  set a [expr $b+3]
  break
} -match rec -result {}
catch {append a [expr $a+1]} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
