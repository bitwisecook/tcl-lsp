package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {puts $a(1)}
array set a {1 one}
