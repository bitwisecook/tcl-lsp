package require tcltest
namespace import ::tcltest::test
test t1 {d} -setup {set n 1} -body {}
test u$n {d} -body {}
