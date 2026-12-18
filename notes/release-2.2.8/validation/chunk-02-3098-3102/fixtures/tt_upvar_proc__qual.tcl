package require tcltest
proc run {} {
    ::tcltest::test t1 {d} -body {upvar 1 loc y; set y 1}
    ::tcltest::test t2 {d} -body {puts $loc}
}
run
