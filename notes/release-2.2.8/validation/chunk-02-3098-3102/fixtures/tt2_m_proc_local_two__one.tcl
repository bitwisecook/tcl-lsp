package require tcltest
namespace import ::tcltest::test
proc run {} {
    set n 1
    test a$n {d} -body {}
    test b$n {d} -body {}
}
run
