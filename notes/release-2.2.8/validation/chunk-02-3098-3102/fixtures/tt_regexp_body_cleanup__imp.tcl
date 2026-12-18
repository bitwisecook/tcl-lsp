package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {regexp {a} a m} -cleanup {puts $m}
