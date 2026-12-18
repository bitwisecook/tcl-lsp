package require tcltest
set n 1
if {1} {
    ::tcltest::test a {d} -body {}
    ::tcltest::test b$n {d} -body {}
}
