package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {regexp {a} a m(1); puts $m(2)}
