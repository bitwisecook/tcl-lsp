package require tcltest
namespace import ::tcltest::test
set n 1
test t1 {d} -body {}
puts hi
test u$n {d} -body {}
