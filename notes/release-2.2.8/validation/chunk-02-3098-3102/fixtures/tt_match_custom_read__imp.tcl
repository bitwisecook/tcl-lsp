package require tcltest
namespace import ::tcltest::*
proc mine {e a} {expr {$e eq $a}}
customMatch mine mine
test t1 {d} -body {puts $x} -match mine -result 1
