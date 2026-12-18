package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {if {[info exists x]} {puts $x}}
