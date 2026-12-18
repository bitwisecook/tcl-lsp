package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {array set a {1 one}}
test t2 {d} -body {puts $a(1)}
