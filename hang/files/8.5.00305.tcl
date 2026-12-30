# @@00305@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set a 1
::tcltest::test t-0 d -constraints {} -body {
  uplevel #0 {foreach n {1 2} {set n [f $n]}; expr {((true < 1.5) ** $n)}}
  set ::n [f $a]
  set c [f $c]
} -returnCodes error -match rec -result {}
catch {set a [expr {2}]} r; puts "S:$r"
::tcltest::test t-1 d -body {
  set n [expr {$n}]
  set b [list $c 1]
  puts "Q:[expr {$c}]"
  set b [expr "$n * 2"]
  error [llength $b]
} -cleanup {
  proc f {x} {global b; set n 4; return [expr {((1.5 == $x) < !{a})}]}
  puts "R:$b"
} -setup {
  puts "R:$c"
  trace add variable n write tr
  puts "Q:[info exists a]"
  lappend n 1.50
} -match rec -result {}
catch {unset c} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
