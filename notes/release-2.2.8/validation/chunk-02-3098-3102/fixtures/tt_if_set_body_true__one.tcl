package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {if {1} {set x 1}; puts $x}
