package require tcltest
proc run {} {
    ::tcltest::test t1 {d} -body {regexp {a} a m; puts $m}
}
run
