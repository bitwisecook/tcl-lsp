package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {catch {set x 1}; puts $x}
