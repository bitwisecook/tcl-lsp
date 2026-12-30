# @@00284@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set c 08
set n 08
::tcltest::test t-0 d -setup {
  proc f {x} {global n; set b 4; return [expr {("x" * (1 eq 1.5))}]}
  if {(("x" % true) + (1 eq $b))} {set b [string toupper ab$c]; incr b 2} else {if {int(("x" < 1.5))} {unset -nocomplain n; unset b} else {puts "R:[expr {((0 * true) ** ("x" % {a}))}]"; puts "R:[expr {{a}}]"}}
} -body {
  set a {$a}
  set a $n
  expr $a
  catch {set n [info exists a]; ::tcltest::test in-1 d -body {set c [f $a]; puts "R:[expr {($c ? ($b || "x") : ($b eq $b))}]"} -match rec -result {}} 
  set b [expr $b+2]
} -cleanup {
  set a 08
  if {((07 ** {a}) || (0 % [set n]))} {incr n ; lappend c [string toupper ab$c]} else {set n [lindex {p q r} 2]}
  append n [catch {expr $c}]
} -returnCodes {0 1 2 3 4} -match rec -result {}
catch {return [expr $n+0]} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
