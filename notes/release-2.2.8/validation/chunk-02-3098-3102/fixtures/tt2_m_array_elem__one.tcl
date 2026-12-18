package require tcltest
namespace import ::tcltest::test
set a(1) 1
test t1 {d} -body {}
test u$a(1) {d} -body {}
