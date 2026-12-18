package require tcltest
namespace import ::tcltest::*
set n 1
if {$n} {
    test t$n {d} -body {}
}
