package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {set d {a 1}; dict with d {}; puts $a}
