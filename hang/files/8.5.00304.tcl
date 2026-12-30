# @@00304@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

namespace eval z {
::tcltest::test t-0 d -constraints nosuch -body {
  namespace eval q {return [join {a b} -]; set c [info exists c]}
  expr {$b}
} -cleanup {
  set n [string length $a]
  incr c 2
  puts "R:[expr {($n ? 0 : (1 / true))}]"
} -match rec -result {}
}
::tcltest::test t-1 d -body {
  catch {append n [f $a]; append n $n} 
  catch {set a {$a}} 
  puts "R:$b"
} -cleanup {
  puts "R:$b"
  switch $c {1 {puts "Q:[info exists n]"; unset n} default {set a 2}}
  append n x
  catch {uplevel #0 {incr b $a; set b {}}} m
  return "1 + 2"
} -match rec -result {}
catch {puts "P:[expr {(("x" + 07) - (07 + 3))}]"} r; puts "S:$r"
::tcltest::test t-2 d -setup {
  incr b 
  switch $n {1 {unset -nocomplain n; set ::n [info exists a]} default {foreach n {1 2} {set c [expr {(("x" ? $b : $c) || 07)}]; set a [list $b 1]}}}
  set a [llength $c]
  error [lindex {p q r} 2]
} -body {
  puts "P:[expr {07}]"
} -match rec -result {}
catch {lappend c [list $a 1]} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
