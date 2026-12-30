# @@00283@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

catch {
::tcltest::test t-0 d -body {
  set a {a b}
  for {set i 0} {$i < 2} {incr i} {set a $b}
  unset -nocomplain n
} -cleanup {
  set n [lindex {p q r} 2]
  unset c
  break
} -returnCodes {ok error return} -match rec -result {}
}
catch {foreach b {1 2} {puts "R:$c"; set b [string length $n]}} r; puts "S:$r"
if {[info exists a]} {
::tcltest::test t-1 d -setup {
  uplevel 0 {append a "$c-$c"; puts "P:[info exists b]"}
  error {}
  set b [join {a b} -]
} -body {
  eval {eval {set b $b}; lappend c [info exists n]}
} -cleanup {
  break
  expr $b + $c
  eval {error 1}
} -match rec -result {}
}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
