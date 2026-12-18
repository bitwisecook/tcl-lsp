package require tcltest
namespace import ::tcltest::test
test t1 {d} -body {set n 1}
test u$n {d} -body {}
