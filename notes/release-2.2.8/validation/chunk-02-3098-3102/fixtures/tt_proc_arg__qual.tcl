package require tcltest
proc run {n} {
    ::tcltest::test t$n {d} -body {}
}
run 1
