package require tcltest
namespace import ::tcltest::test
test t2 {d} -body {puts [dict get $d a]}
