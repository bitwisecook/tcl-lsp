package require tcltest
namespace import ::tcltest::test
proc run {n} {
    test a$n {d} -body {}
    test b$n {d} -body {}
}
run 1
