# @@00296@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -constraints nosuch -body {
  expr {(!0 ne (2 < true))}
  set a {[set b 5]}
} -match rec -result {}
catch {set n [catch {expr $a}]} r; puts "S:$r"
::tcltest::test t-1 d -constraints {} -setup {
  foreach a {1 2} {foreach n {1 2} {append a [lindex {p q r} 1]; incr n $c}; uplevel #0 {append b $c}}
  trace add variable b write tr
  foreach b {1 2} {puts "P:[info exists b]"; puts "R:[info exists b]"}
} -body {
  continue
  unset -nocomplain n
  set n [join {a b} -]
} -cleanup {
  set n [info exists a]
} -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
