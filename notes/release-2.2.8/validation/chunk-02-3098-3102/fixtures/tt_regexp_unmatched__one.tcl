package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {regexp {z} a m; puts $m}
