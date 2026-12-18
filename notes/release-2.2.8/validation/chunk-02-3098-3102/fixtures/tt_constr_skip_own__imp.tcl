package require tcltest
namespace import ::tcltest::*
test t1 {d} -constraints nope -body {puts $x}
