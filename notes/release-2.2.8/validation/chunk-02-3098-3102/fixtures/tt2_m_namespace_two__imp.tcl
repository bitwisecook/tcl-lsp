package require tcltest
namespace import ::tcltest::*
namespace eval ns {
    variable n 1
    test a {d} -body {}
    test b$n {d} -body {}
}
