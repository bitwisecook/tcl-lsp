package require tcltest
namespace import ::tcltest::*
proc run {n} {
    test t$n {d} -body {}
}
run 1
