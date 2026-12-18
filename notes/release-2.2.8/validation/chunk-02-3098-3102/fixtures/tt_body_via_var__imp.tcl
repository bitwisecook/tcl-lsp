package require tcltest
namespace import ::tcltest::*
set b {puts $x}
test t1 {d} -body $b
