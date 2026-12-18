package require tcltest
namespace import ::tcltest::test
test t1 {d} -setup {regexp {a} a m} -body {puts $m}
