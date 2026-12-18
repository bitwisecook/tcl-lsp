package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {global gg; set gg 1}
test t2 {d} -body {puts $gg}
