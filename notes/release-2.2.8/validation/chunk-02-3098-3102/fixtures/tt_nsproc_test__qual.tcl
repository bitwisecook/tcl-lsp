package require tcltest
namespace eval ns {
    set n 1
    ::tcltest::test t$n {d} -body {}
}
