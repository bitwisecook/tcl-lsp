package require tcltest
if {1} { tcltest::testConstraint hasX [info exists x] }
tcltest::test a {} -constraints hasX -body { set x } -result 1
