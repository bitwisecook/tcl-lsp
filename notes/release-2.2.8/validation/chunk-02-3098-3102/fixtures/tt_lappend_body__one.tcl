package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {lappend l a}
test t2 {d} -body {puts $l}
