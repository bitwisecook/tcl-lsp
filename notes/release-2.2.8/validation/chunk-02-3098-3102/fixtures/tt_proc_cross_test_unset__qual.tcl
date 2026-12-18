package require tcltest
proc run {} {
    ::tcltest::test t2 {d} -body {puts $x}
}
run
