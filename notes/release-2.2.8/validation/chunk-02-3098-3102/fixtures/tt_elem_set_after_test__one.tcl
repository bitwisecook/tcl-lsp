package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {puts $a(1)}
set a(1) 1
