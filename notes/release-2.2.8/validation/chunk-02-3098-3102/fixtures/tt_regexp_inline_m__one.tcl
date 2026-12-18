package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {regexp -inline {a} a m; puts $m}
