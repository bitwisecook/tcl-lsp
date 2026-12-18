package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {scan x %d n; puts $n}
