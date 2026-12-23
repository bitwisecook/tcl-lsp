package require tcltest
proc p {} {
    set y [info exists x]; set y 1
    ::tcltest::testConstraint hasx $y
    ::tcltest::test t1 {d} -constraints hasx -body {puts $x}
}
p
