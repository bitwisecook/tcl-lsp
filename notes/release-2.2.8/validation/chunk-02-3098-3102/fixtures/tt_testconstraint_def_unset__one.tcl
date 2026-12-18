package require tcltest
namespace import ::tcltest::test
::tcltest::testConstraint hasx $nope
test t1 {d} -constraints hasx -body {}
