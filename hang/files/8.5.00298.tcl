# @@00298@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -constraints {} -setup {
  error [catch {expr {(int("x") eq {a})}}]
  error [string toupper ab$n]
  puts "R:[info exists a]"
  switch $c {1 {::tcltest::test in-1 d -body {unset -nocomplain n; incr c } -match rec -result {}} default {proc f {x} {global b; set a 4; return [expr {(1.5 < ("x" || "x"))}]}; ::tcltest::test in-1 d -body {incr b } -match rec -result {}}}
  set ::c [join {a b} -]
} -body {
  namespace eval q {switch $n {1 {append b [expr $a+3]; unset -nocomplain a} default {puts "P:[info exists c]"; puts "R:[info exists n]"}}}
  if {0} {append n [catch {expr $a + $c}]; proc f {x} {global n; set b 4; return [expr {({a} / (1.5 ? $x : {a}))}]}} else {set n [join {a b} -]; error "$b-$b"}
} -cleanup {
  set n {}
  return [expr $a]
} -returnCodes {ok error return} -match rec -result {}
catch {eval {puts "P:$b"; unset -nocomplain n}} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
