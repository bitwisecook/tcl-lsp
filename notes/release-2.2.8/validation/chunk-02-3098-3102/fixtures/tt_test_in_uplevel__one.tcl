package require tcltest
namespace import ::tcltest::test
proc rt {} {uplevel 1 {test t1 {d} -body {set x 1}}}
rt
test t2 {d} -body {puts $x}
