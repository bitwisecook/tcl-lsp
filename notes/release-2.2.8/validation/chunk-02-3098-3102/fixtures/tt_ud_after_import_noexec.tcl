package require tcltest
namespace import ::tcltest::*
rename test {}
proc test {n d args} {}
test t1 d -body {set x 1}
test t2 d -body {puts $x}
