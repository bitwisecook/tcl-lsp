package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {regexp -indices {a} a m; puts $m}
