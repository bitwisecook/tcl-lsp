package require tcltest
namespace eval ns {
    variable n 1
    ::tcltest::test a {d} -body {}
    ::tcltest::test b$n {d} -body {}
}
