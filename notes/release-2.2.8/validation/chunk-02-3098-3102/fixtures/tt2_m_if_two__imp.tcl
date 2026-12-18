package require tcltest
namespace import ::tcltest::*
set n 1
if {1} {
    test a {d} -body {}
    test b$n {d} -body {}
}
