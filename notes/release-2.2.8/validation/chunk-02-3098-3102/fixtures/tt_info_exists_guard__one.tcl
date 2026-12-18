package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {if {[info exists x]} {puts $x}}
