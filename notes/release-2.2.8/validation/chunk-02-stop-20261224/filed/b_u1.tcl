package require tcltest
tcltest::testConstraint hasX [info exists x]
tcltest::test a {} -body { set x 1; unset x; set x } -result 1
