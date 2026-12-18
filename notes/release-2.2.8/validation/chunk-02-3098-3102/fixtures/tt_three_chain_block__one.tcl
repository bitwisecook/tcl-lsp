package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set x 1}
if {[llength $::argv] > 5} {puts hi}
test t2 {d} -body {puts $x}
