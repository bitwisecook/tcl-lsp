package require tcltest
namespace import ::tcltest::test
set n 1
catch {
    test a {d} -body {}
    test b$n {d} -body {}
}
