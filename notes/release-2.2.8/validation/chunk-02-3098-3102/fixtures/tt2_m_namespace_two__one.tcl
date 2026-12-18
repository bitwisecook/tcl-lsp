package require tcltest
namespace import ::tcltest::test
namespace eval ns {
    variable n 1
    test a {d} -body {}
    test b$n {d} -body {}
}
