package require tcltest
namespace import ::tcltest::*
proc test {n d args} {uplevel 1 [dict get $args -body]}
test t1 d -body {set x 1}
test t2 d -body {puts $x}
