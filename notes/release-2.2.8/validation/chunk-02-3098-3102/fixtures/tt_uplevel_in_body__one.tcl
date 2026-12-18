package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {uplevel 1 {set x 1}}
test t2 {d} -body {puts $x}
