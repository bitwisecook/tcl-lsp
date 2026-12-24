package require tcltest
set x 1
tcltest::testConstraint hasX [apply {{} {upvar #0 x y; info exists y}}]
tcltest::test a {} -constraints hasX -body { set x } -result 1
