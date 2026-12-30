# @@00316@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set b 08
::tcltest::test t-0 d -setup {
  uplevel #0 {uplevel #0 {puts "P:$c"; set a {[set b 5]}}}
  uplevel 0 {return [expr {(!2 % true)}]; eval {puts "Q:$b"}}
  set ::b [string toupper ab$a]
} -body {
  puts "Q:[info exists n]"
  return {$a}
  namespace eval q {foreach b {1 2} {set n [catch {expr $n}]; puts "R:[expr {(($n && 1) / abs(2))}]"}}
  foreach c {1 2} {set b 08; set b [string toupper ab$b]}
  expr $b
} -match rec -result {}
catch {eval {set n $c}} r; puts "S:$r"
if {[info exists a]} {
::tcltest::test t-1 d -setup {
  foreach a {1 2} {return [expr {[set c]}]}
  lappend b [lindex {p q r} 1]
} -body {
  uplevel 0 {::tcltest::test in-1 d -body {if {(double({a}) + (1.5 < $a))} {puts "Q:[info exists b]"; if {{a}} {puts "P:[expr {0}]"} else {incr b }} else {set c $n}} -match rec -result {}; if {(3 == (0 == {a}))} {puts "P:[info exists a]"} else {puts "P:$a"; lappend c [list $b 1]}}
  trace add variable n write tr
  namespace eval q {if {(({a} % $n) ** !1)} {unset n; unset -nocomplain b} else {lappend c [f $n]}}
  set b [join {a b} -]
  puts "R:$a"
} -match rec -result {}
}
::tcltest::test t-2 d -body {
  continue
  unset a
} -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
