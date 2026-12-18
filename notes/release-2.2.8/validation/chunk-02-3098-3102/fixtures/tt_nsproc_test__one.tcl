package require tcltest
namespace import ::tcltest::test
namespace eval ns {
    set n 1
    test t$n {d} -body {}
}
