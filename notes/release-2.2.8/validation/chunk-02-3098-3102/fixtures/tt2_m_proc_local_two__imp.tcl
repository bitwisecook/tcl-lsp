package require tcltest
namespace import ::tcltest::*
proc run {} {
    set n 1
    test a$n {d} -body {}
    test b$n {d} -body {}
}
run
