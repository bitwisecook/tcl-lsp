package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {variable vv; set vv 1}
test t2 {d} -body {variable vv; puts $vv}
