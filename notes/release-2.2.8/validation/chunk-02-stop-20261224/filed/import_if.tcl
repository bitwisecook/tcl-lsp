package require tcltest
namespace import ::tcltest::*
if {1} { testConstraint hasX [info exists x] }
test a {} -constraints hasX -body { set x } -result 1
