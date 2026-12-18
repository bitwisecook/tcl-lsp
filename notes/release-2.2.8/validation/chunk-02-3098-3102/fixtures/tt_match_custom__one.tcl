package require tcltest
namespace import ::tcltest::test
proc mine {e a} {expr {$e eq $a}}
::tcltest::customMatch mine mine
test t1 {d} -body {set x 1} -match mine -result 1
test t2 {d} -body {puts $x}
