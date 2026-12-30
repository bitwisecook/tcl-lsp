# @@00310@@
package require tcltest
::tcltest::configure -verbose {}
proc rec {e a} {puts "res:$a"; return 1}
::tcltest::customMatch rec rec
proc tr {n1 n2 op} {upvar 1 $n1 w; puts "tr:$w"; set w 9}
proc f {x} {global a; append a z; return 2}
::tcltest::testConstraint yes 1

::tcltest::test t-0 d -setup {
  uplevel 0 {uplevel 0 {puts "Q:[info exists n]"}}
} -body {
  set b [expr $n + $a]
  trace add variable a write tr
  puts "R:[expr {$n}]"
  append a [lindex {p q r} 2]
} -match rec -result {}
::tcltest::test t-1 d -constraints {} -body {
  puts "P:$b"
  set i 0; while {$i < 1} {uplevel 0 {set b [lindex {p q r} 1]; if {0} {set c [expr $b + $b]; unset -nocomplain a} else {if {((1 / 07) eq ({a} ne $n))} {if {abs(!"x")} {set n [list $a 1]; set a "$b-$b"} else {lappend c [f $b]; incr c 2}; incr a $c} else {set a {1 }}}}; incr i}
  puts "R:[info exists n]"
  trace add variable a write tr
} -match rec -result {}
foreach w {a b c n i m ::q::a ::z::a} {if {[info exists $w]} {puts "E:$w=[set $w]"}}
puts "F:$::tcltest::numTests(Failed) $::tcltest::numTests(Skipped)"
