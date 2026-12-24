package require tcltest
proc drop {} { unset -nocomplain ::x }
tcltest::testConstraint hasX [info exists x]
tcltest::test a {} -body { set x 1; drop; set x } -result 1
