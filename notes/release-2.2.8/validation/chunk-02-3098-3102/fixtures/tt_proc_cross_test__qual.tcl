package require tcltest
proc run {} {
    ::tcltest::test t1 {d} -body {set x 1}
    ::tcltest::test t2 {d} -body {puts $x}
}
run
