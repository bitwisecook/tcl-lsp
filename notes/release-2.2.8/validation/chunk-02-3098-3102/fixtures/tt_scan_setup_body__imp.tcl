package require tcltest
namespace import ::tcltest::*
test t1 {d} -setup {scan 12 %d n} -body {puts $n}
