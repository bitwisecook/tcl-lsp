package require tcltest
namespace import ::tcltest::test
proc run {} {
    set n 5
    test t$n {d} -body {}
}
run
