package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set x abc} -match regexp -result {^a}
test t2 {d} -body {puts $x}
