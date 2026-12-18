package require tcltest
namespace import ::tcltest::test
set c yes
::tcltest::testConstraint yes 1
test t1 {d} -constraints $c -body {}
