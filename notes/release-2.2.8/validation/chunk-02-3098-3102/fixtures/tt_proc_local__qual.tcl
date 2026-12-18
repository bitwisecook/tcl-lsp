package require tcltest
proc run {} {
    set n 5
    ::tcltest::test t$n {d} -body {}
}
run
