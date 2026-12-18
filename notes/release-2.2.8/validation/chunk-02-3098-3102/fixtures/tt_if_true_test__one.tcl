package require tcltest
namespace import ::tcltest::test
set n 1
if {$n} {
    test t$n {d} -body {}
}
