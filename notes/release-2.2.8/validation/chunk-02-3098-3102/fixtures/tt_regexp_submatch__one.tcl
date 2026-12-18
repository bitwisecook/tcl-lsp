package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {regexp {(a)(b)} ab all s1 s2; puts $s2}
