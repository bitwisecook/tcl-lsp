package require tcltest
namespace import ::tcltest::test
proc mine {e a} {expr {$e eq $a}}
::tcltest::customMatch mine mine
test t1 {d} -body {puts $x} -match mine -result 1
