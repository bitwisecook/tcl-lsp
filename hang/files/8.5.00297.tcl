# @@00297@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set c 1.50
set n 0x1F
::tcltest::test t-0 d -setup {
  namespace eval q {error [expr "$b * 2"]; expr $c + $b}
  return [f $n]
  puts "P:[info exists n]"
} -body {
  lappend n [list $c 1]
} -match rec -result {}
namespace eval z {
::tcltest::test t-1 d -setup {
  puts "Q:$a"
} -body {
  set i 0; while {$i < 1} {expr {(1 * (1 / 3))}; set a [expr {1}]; incr i}
  if {((1 + 1.5) ne ($a == 2))} {puts "P:[expr {(({a} % 3) ** 0)}]"} else {uplevel 0 {set n [f $b]; set c [join {a b} -]}}
  uplevel #0 {set ::b [string length $c]; unset -nocomplain n}
} -cleanup {
  expr $b + $c
  ::tcltest::test in-1 d -body {if {true} {puts "P:[info exists b]"} else {set b "$c-$n"; puts "R:$a"}} -match rec -result {}
  puts "P:[info exists a]"
  unset -nocomplain a
  puts "R:[info exists a]"
} -match rec -result {}
}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
