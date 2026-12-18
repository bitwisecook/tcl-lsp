package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {scan 12 %d n}
test t2 {d} -body {puts $n}
