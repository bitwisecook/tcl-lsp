package require tcltest
proc run {} {
    ::tcltest::test t1 {d} -body {puts $x}
    set x 1
}
run
