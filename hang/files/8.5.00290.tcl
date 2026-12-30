# @@00290@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

set c no
set a 1e3
::tcltest::test t-0 d -body {
  append n "$a-$b"
  set n {}
} -cleanup {
  eval {set n 08}
  uplevel 0 {set c [lindex {p q r} 0]; uplevel #0 {set a [join {a b} -]; lappend c [llength $b]}}
  eval {set n [string length $b]; unset a}
} -returnCodes {ok error return} -match rec -result {}
catch {incr n 2} r; puts "S:$r"
::tcltest::test t-1 d -setup {
  puts "R:[expr {(3 < 1.5)}]"
  set a "$n-$c"
} -body {
  trace add variable c write tr
  eval {set n {}}
} -cleanup {
  set n [info exists n]
  set c [f $n]
  if {(($n * 2) || {a})} {unset c; return {1 }} else {expr $n+2}
  if {((07 - 1.5) || 1)} {unset a} else {namespace eval q {set b [lindex {p q r} 1]; set n [list $b 1]}; set b [string length $c]}
  uplevel #0 {continue; foreach a {1 2} {set n [lindex {p q r} 2]}}
} -returnCodes 1 -match rec -result {}
::tcltest::test t-2 d -constraints {} -setup {
  trace add variable c write tr
  error [expr {(("x" - 0) - {a})}]
  set ::b [info exists a]
  if {($n * 1)} {proc f {x} {global c; set a 4; return [expr {$x}]}; expr {((0 == 3) ** (0 ne [set a]))}} else {set i 0; while {$i < 3} {puts "R:[info exists c]"; incr i}; unset -nocomplain a}
} -body {
  lappend c [string length $a]
  return [expr "$c * 2"]
  trace add variable n write tr
  return [expr $a]
  uplevel #0 {set n "1 + 2"; set ::c [string toupper ab$n]}
} -cleanup {
  proc f {x} {global n; set b 4; return [expr {double(1.5)}]}
  incr b $b
  set ::a [list $c 1]
  unset b
} -returnCodes {ok error return} -match rec -result {}
catch {eval {set b [llength $c]}} r; puts "S:$r"
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
