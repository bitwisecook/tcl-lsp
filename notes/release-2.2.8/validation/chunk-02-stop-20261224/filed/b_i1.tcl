package require tcltest
namespace import ::tcltest::*
foreach c {hasX} { testConstraint $c [info exists x] }
test a {} -constraints hasX -body { set x } -result 1
