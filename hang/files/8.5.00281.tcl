# @@00281@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set c -3
set n 0
catch {
::tcltest::test t-0 d nosuch {
  trace add variable b write tr
} {}
}
catch {expr "$b * 2"} r; puts "S:$r"
::tcltest::test t-1 d -setup {
  set c [expr {$a}]
} -body {
  ::tcltest::test in-1 d -body {switch $b {1 {puts "P:[info exists a]"; append n {}} default {puts "R:[info exists b]"}}} -match rec -result {}
  set n [llength $c]
  set b [f $a]
  set b 0
  uplevel 0 {proc f {x} {global n; set a 4; return [expr {1.5}]}; puts "Q:[info exists b]"}
} -cleanup {
  return [expr {[set n]}]
  proc f {x} {global n; set b 4; return [expr {2}]}
  incr c 2
} -returnCodes error -match rec -result {}
::tcltest::test t-2 d -setup {
  set a 0
  puts "P:[expr {[set b]}]"
} -body {
  foreach c {1 2} {for {set i 0} {$i < 2} {incr i} {puts "Q:$b"; set n [expr $b]}; expr {[set b]}}
  for {set i 0} {$i < 2} {incr i} {for {set i 0} {$i < 2} {incr i} {puts "R:$c"; puts "Q:[info exists a]"}}
} -match rec -result {}
catch {set ::c {a b}} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
