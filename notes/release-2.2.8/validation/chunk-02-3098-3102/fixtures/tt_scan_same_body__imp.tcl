package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {scan 12 %d n; puts $n}
