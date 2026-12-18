package require tcltest
namespace import ::tcltest::*
set c yes
testConstraint yes 1
test t1 {d} -constraints $c -body {}
