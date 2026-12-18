package require tcltest
proc run {} {
    set n 1
    ::tcltest::test a$n {d} -body {}
    ::tcltest::test b$n {d} -body {}
}
run
