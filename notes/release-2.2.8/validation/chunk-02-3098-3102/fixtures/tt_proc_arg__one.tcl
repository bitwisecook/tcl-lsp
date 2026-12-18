package require tcltest
namespace import ::tcltest::test
proc run {n} {
    test t$n {d} -body {}
}
run 1
