package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {if {[llength $::argv] > 5} {set x 1}}
test t2 {d} -body {puts $x}
