package require tcltest
namespace import ::tcltest::*
proc mine {e a} {expr {$e eq $a}}
customMatch mine mine
test t1 {d} -body {set x 1} -match mine -result 1
test t2 {d} -body {puts $x}
