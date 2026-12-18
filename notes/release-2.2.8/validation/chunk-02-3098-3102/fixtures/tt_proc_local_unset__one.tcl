package require tcltest
namespace import ::tcltest::test
proc run {} {
    test t$n {d} -body {}
}
run
