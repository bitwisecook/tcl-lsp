package require tcltest
namespace import ::tcltest::*
testConstraint hasX [info exists x]
test a {} -constraints hasX -body { set x } -result 1
