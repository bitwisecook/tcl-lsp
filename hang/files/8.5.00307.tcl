# @@00307@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set b 07
set c {a b}
proc g0 {} {
::tcltest::test t-0 d -body {
  eval {set c 0x1F}
  lappend c [string toupper ab$n]
  if {(($a || true) == ("x" < "x"))} {uplevel #0 {set n [catch {expr $a + $n}]}; proc f {x} {global n; set b 4; return [expr {double(07)}]}} else {puts "R:$c"}
  set c {[set b 5]}
} -match rec -result {}
}
catch {g0}
catch {set a [string length $n]} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
