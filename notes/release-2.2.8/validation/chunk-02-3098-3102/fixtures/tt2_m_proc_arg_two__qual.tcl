package require tcltest
proc run {n} {
    ::tcltest::test a$n {d} -body {}
    ::tcltest::test b$n {d} -body {}
}
run 1
