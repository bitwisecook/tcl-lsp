package require tcltest 2.2
namespace import ::tcltest::*
test t1 d -body {set x 1}
test t2 d -body {puts $x}
