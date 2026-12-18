package require tcltest
proc run {} {
    ::tcltest::test t1 {d} -body {global gg; set gg 1}
    ::tcltest::test t2 {d} -body {global gg; puts $gg}
}
run
