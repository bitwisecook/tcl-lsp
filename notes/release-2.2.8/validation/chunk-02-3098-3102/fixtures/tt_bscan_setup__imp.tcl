package require tcltest
namespace import ::tcltest::*
test t1 {d} -setup {binary scan \x01 c n} -body {puts $n}
