package require tcltest
namespace import ::tcltest::test
set i 0
while {$i < 2} {
    test t$i {d} -body {}
    incr i
}
