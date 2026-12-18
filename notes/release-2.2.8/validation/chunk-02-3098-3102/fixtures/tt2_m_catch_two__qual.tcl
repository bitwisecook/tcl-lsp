package require tcltest
set n 1
catch {
    ::tcltest::test a {d} -body {}
    ::tcltest::test b$n {d} -body {}
}
