package require tcltest
namespace import ::tcltest::*
set n 1
catch {
    test a {d} -body {}
    test b$n {d} -body {}
}
