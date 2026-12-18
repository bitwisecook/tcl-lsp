package require tcltest
namespace import ::tcltest::*
proc run {} {
    set n 5
    test t$n {d} -body {}
}
run
