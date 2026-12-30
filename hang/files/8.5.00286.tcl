# @@00286@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set a 07
set c 1
set a 1.50
namespace eval z {
::tcltest::test t-0 d -constraints nosuch -setup {
  namespace eval q {append a [list $a 1]}
} -body {
  lappend n $b
  unset a
  puts "R:$c"
  puts "Q:[expr {07}]"
} -match rec -result {}
}
::tcltest::test t-1 d -body {
  ::tcltest::test in-1 d -body {uplevel 0 {puts "R:[info exists c]"}} -match rec -result {}
  proc f {x} {global b; set a 4; return [expr {($x / (2 * [set b]))}]}
  trace add variable n write tr
  proc f {x} {global b; set a 4; return [expr {0}]}
} -cleanup {
  trace add variable a write tr
  set a [lindex {p q r} 2]
} -returnCodes {ok error return} -match rec -result {}
catch {puts "P:[expr {((2 || $a) && 2)}]"} r; puts "S:$r"
::tcltest::test t-2 d -setup {
  set a [llength $n]
  break
  proc f {x} {global c; set b 4; return [expr {({a} + abs("x"))}]}
} -body {
  uplevel #0 {append c [lindex {p q r} 0]; incr b 2}
  set c [info exists b]
  set a [string toupper ab$b]
} -cleanup {
  proc f {x} {global c; set b 4; return [expr {((1 || 2) - double(true))}]}
} -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
