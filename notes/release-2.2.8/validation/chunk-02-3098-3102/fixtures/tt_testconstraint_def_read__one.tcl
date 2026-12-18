package require tcltest
namespace import ::tcltest::test
::tcltest::testConstraint hasx [info exists x]
test t1 {d} -constraints hasx -body {puts $x}
